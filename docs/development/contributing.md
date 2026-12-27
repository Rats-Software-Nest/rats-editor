# Desenvolvimento

Atualize o clone inicial na `develop` por fast-forward. Crie um worktree e uma
branch para cada mudança. Abra um PR para `develop`, revise o diff e aguarde
os checks obrigatórios antes do merge. A `develop` do rats-editor exige zero
aprovações de outros revisores. Após o merge, atualize a `develop` local e
remova o worktree. Consulte o `AGENTS.md` na raiz.

## Validação local

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets --all-features --jobs 5
cargo build --locked --workspace --all-targets --all-features --jobs 5
cargo test --locked --workspace --all-targets --all-features --jobs 5
cargo test --locked --workspace --doc --all-features --jobs 5
cargo clippy --locked --workspace --all-targets --all-features --jobs 5 -- -D warnings
scripts/check-crates.sh
git diff --check
```

Os testes verificam as seleções do parser, precedência, caminhos, códigos de saída,
estado inicial e causas de falhas. Os testes de caminhos não UTF-8 são executados
em Unix.

## Documentação

Com Python 3.12 e o toolchain Rust instalados:

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install -r docs/requirements.txt
RUSTDOCFLAGS="-D warnings" docs/build.sh
```

Abra `target/site/index.html`. O Sphinx gera o guia e incorpora o Rustdoc em
`target/site/rustdoc/`. Use `CHANGELOG.md` da raiz como fonte do changelog.
A CI valida o site no PR e fornece seu artefato para inspeção.

GitHub Pages monta o site a partir de `develop` em `/develop/` e, após a
promoção, de `main` na raiz do site. A documentação de cada branch mostra a
versão declarada no manifesto. Releases Linux são acionadas na `main` após
promoção aprovada, com versão estável, changelog, binário e checksum.
