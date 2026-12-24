#!/bin/sh
# Confere os tipos do código exclusivo do Windows a partir de macOS ou Linux.
# `cargo check` não liga o binário, então um compilador C de fachada basta para as dependências nativas.
# Isto não executa testes nem gera um programa: a execução no Windows continua sendo feita pelo CI ou num PC.
# Requisito: rustup target add x86_64-pc-windows-gnu
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
stubs=$(mktemp -d)
trap 'rm -rf "$stubs"' EXIT
cat > "$stubs/stub" <<'STUB'
#!/bin/sh
previous=""
for argument in "$@"; do
  case "$previous" in -o|--output) : > "$argument" ;; esac
  case "$argument" in
    *.a|*.lib) [ -e "$argument" ] || : > "$argument" ;;
    -o?*) : > "${argument#-o}" ;;
  esac
  previous="$argument"
done
case "$*" in *--version*|*-v*) echo "gcc (stub) 13.0.0" ;; esac
STUB
chmod +x "$stubs/stub"
for tool in gcc g++ ar ranlib windres dlltool; do
  ln -s stub "$stubs/x86_64-w64-mingw32-$tool"
done
ln -s stub "$stubs/windres"
PATH="$stubs:$PATH" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/src-tauri/target/windows-check}" \
  cargo check --locked --manifest-path "$root/src-tauri/Cargo.toml" \
  --target x86_64-pc-windows-gnu --lib --tests "$@"
