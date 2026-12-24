//! Grupos de editores e suas abas (G.05).

use crate::app::{DocumentId, EditorState, Tab};
use std::fmt;

/// Identificador de grupo, único na interface e nunca reutilizado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupId(u32);

impl GroupId {
    pub fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for GroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "grupo {}", self.0)
    }
}

/// Direção em que os grupos são dispostos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    /// Lado a lado.
    Horizontal,
    /// Um acima do outro.
    Vertical,
}

/// Grupo de editores: documentos exibidos numa mesma área com abas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    id: GroupId,
    documents: Vec<DocumentId>,
    active: Option<DocumentId>,
}

impl Group {
    fn new(id: GroupId) -> Self {
        Self {
            id,
            documents: Vec::new(),
            active: None,
        }
    }

    pub fn id(&self) -> GroupId {
        self.id
    }

    /// Documentos do grupo, sem ordem própria: as abas seguem a ordem global.
    pub fn documents(&self) -> &[DocumentId] {
        &self.documents
    }

    pub fn active(&self) -> Option<DocumentId> {
        self.active
    }

    pub fn contains(&self, id: DocumentId) -> bool {
        self.documents.contains(&id)
    }

    fn add(&mut self, id: DocumentId) {
        if !self.contains(id) {
            self.documents.push(id);
        }
        self.active = Some(id);
    }

    /// Tira um documento do grupo. `order` é uma ordem global que ainda contém
    /// o documento; a aba seguinte (ou, no fim, a anterior) assume.
    fn remove(&mut self, id: DocumentId, order: &[DocumentId]) {
        self.documents.retain(|&other| other != id);
        if self.active == Some(id) {
            let position = order.iter().position(|&other| other == id).unwrap_or(0);
            let after = order[position..]
                .iter()
                .find(|other| self.contains(**other));
            let before = order[..position]
                .iter()
                .rev()
                .find(|other| self.contains(**other));
            self.active = after.or(before).copied();
        }
    }
}

/// Conjunto de grupos. Sempre há pelo menos um grupo.
///
/// Um documento pode estar em mais de um grupo (duas vistas do mesmo
/// arquivo). O estado central continua sendo a fonte dos documentos abertos:
/// [`EditorGroups::sync`] tira dos grupos os documentos fechados e põe no grupo
/// ativo os recém-abertos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorGroups {
    groups: Vec<Group>,
    active: GroupId,
    orientation: Orientation,
    last_id: u32,
    /// Ordem dos documentos na última sincronização, para achar a aba vizinha
    /// de um documento que já saiu do estado.
    known: Vec<DocumentId>,
}

/// O que uma sincronização mudou.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Synced {
    /// Documentos ou documento ativo de algum grupo.
    pub tabs: bool,
    /// Grupos removidos ou grupo ativo trocado.
    pub layout: bool,
}

impl Default for EditorGroups {
    fn default() -> Self {
        Self {
            groups: vec![Group::new(GroupId(1))],
            active: GroupId(1),
            orientation: Orientation::Horizontal,
            last_id: 1,
            known: Vec::new(),
        }
    }
}

impl EditorGroups {
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn active(&self) -> GroupId {
        self.active
    }

    pub fn active_group(&self) -> &Group {
        self.group(self.active).expect("grupo ativo existe")
    }

    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Grupos que exibem um documento.
    pub fn containing(&self, id: DocumentId) -> Vec<GroupId> {
        self.groups
            .iter()
            .filter(|group| group.contains(id))
            .map(Group::id)
            .collect()
    }

    /// Abas de um grupo, na ordem global (fixadas primeiro). `active` indica o
    /// documento ativo do grupo.
    pub fn tabs(&self, id: GroupId, state: &EditorState) -> Option<Vec<Tab>> {
        let group = self.group(id)?;
        Some(
            state
                .tabs()
                .into_iter()
                .filter(|tab| group.contains(tab.id))
                .map(|tab| Tab {
                    active: group.active == Some(tab.id),
                    ..tab
                })
                .collect(),
        )
    }

    /// Acompanha o estado central e informa o que mudou.
    ///
    /// Documentos fechados saem de todos os grupos, e a aba vizinha assume nos
    /// grupos em que eram ativos. Um grupo esvaziado por isso é removido, exceto
    /// o último; um grupo recém-criado e vazio continua existindo. Documentos
    /// que não estão em nenhum grupo entram no grupo ativo. O documento ativo do
    /// estado passa a ser o ativo de um grupo que o exibe, preferindo o grupo
    /// ativo; se só outro grupo o exibe, esse grupo se torna o ativo.
    pub fn sync(&mut self, state: &EditorState) -> Synced {
        let before = self.clone();
        let order: Vec<_> = state.documents().iter().map(|d| d.id()).collect();
        let previous = std::mem::take(&mut self.known);
        let mut emptied = Vec::new();
        for group in &mut self.groups {
            let closed: Vec<_> = group
                .documents
                .iter()
                .copied()
                .filter(|id| !order.contains(id))
                .collect();
            for &id in &closed {
                group.remove(id, &previous);
            }
            if !closed.is_empty() && group.documents.is_empty() {
                emptied.push(group.id);
            }
        }
        for id in emptied {
            self.drop_if_empty(id);
        }
        let active = self.active;
        for &id in &order {
            if self.containing(id).is_empty() {
                self.group_mut(active).add(id);
            }
        }
        if let Some(id) = state.active() {
            let target = if self.group_mut(self.active).contains(id) {
                Some(self.active)
            } else {
                self.containing(id).first().copied()
            };
            if let Some(target) = target {
                self.active = target;
                self.group_mut(target).active = Some(id);
            }
        }
        self.known = order;
        Synced {
            tabs: self.groups != before.groups,
            layout: self.groups.len() != before.groups.len() || self.active != before.active,
        }
    }

    /// Torna um grupo ativo.
    pub fn focus(&mut self, id: GroupId) -> Option<()> {
        self.group(id)?;
        self.active = id;
        Some(())
    }

    /// Cria um grupo depois do ativo, com uma vista do documento ativo dele,
    /// e o torna ativo.
    pub fn split(&mut self, orientation: Orientation) -> GroupId {
        self.last_id += 1;
        let id = GroupId(self.last_id);
        let mut group = Group::new(id);
        if let Some(document) = self.active_group().active {
            group.add(document);
        }
        let position = self.position(self.active) + 1;
        self.groups.insert(position, group);
        self.orientation = orientation;
        self.active = id;
        id
    }

    /// Mostra um documento aberto num grupo e o torna ativo ali.
    pub fn show(&mut self, document: DocumentId, id: GroupId, state: &EditorState) -> Option<()> {
        state.document(document)?;
        self.group(id)?;
        self.group_mut(id).add(document);
        self.active = id;
        Some(())
    }

    /// Move um documento de um grupo para outro. Se a origem ficar vazia e
    /// não for o único grupo, ela é removida.
    pub fn move_document(
        &mut self,
        document: DocumentId,
        from: GroupId,
        to: GroupId,
        state: &EditorState,
    ) -> Option<()> {
        if from == to || !self.group(from)?.contains(document) {
            return None;
        }
        self.group(to)?;
        let order: Vec<_> = state.documents().iter().map(|d| d.id()).collect();
        self.group_mut(from).remove(document, &order);
        self.group_mut(to).add(document);
        self.active = to;
        self.drop_if_empty(from);
        Some(())
    }

    /// Fecha um grupo. Documentos que só ele exibia passam para o grupo
    /// vizinho, para que nenhum documento aberto fique sem vista. O último
    /// grupo não pode ser fechado.
    pub fn close(&mut self, id: GroupId) -> Option<()> {
        if self.groups.len() == 1 {
            return None;
        }
        let position = self.position_of(id)?;
        let group = self.groups.remove(position);
        let neighbour = position.saturating_sub(1).min(self.groups.len() - 1);
        let target_id = self.groups[neighbour].id;
        for document in group.documents {
            if self.containing(document).is_empty() {
                self.group_mut(target_id).documents.push(document);
            }
        }
        let target = self.group_mut(target_id);
        if target.active.is_none() {
            target.active = target.documents.first().copied();
        }
        if self.active == id {
            self.active = target_id;
        }
        Some(())
    }

    /// Remove um grupo vazio, desde que não seja o único.
    fn drop_if_empty(&mut self, id: GroupId) {
        let Some(position) = self.position_of(id) else {
            return;
        };
        if self.groups.len() > 1 && self.groups[position].documents.is_empty() {
            self.groups.remove(position);
            if self.active == id {
                self.active = self.groups[position.saturating_sub(1)].id;
            }
        }
    }

    fn position(&self, id: GroupId) -> usize {
        self.position_of(id).expect("grupo existe")
    }

    fn position_of(&self, id: GroupId) -> Option<usize> {
        self.groups.iter().position(|group| group.id == id)
    }

    fn group_mut(&mut self, id: GroupId) -> &mut Group {
        let position = self.position(id);
        &mut self.groups[position]
    }
}
