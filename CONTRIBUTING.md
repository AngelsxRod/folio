# Contribuir a Folio

Las contribuciones se reciben **solo mediante pull requests** (la rama `main` está protegida).

1. Haz un fork y crea una rama.
2. Antes de abrir el PR: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.
3. Describe el cambio y por qué; mantén los PR pequeños y enfocados.
4. El CI debe pasar y el PR necesita la aprobación de la persona mantenedora.

Las vulnerabilidades se reportan en privado: ver [SECURITY.md](SECURITY.md).
