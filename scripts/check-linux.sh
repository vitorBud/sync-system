#!/bin/sh
# Confere os tipos do código para Linux a partir do macOS, sem as bibliotecas do sistema.
# `cargo check` não liga o binário, então um compilador C e um pkg-config de fachada bastam.
# Isto não executa testes nem gera um programa. O que funciona de fato está em docs/linux.md.
# Requisito: rustup target add x86_64-unknown-linux-gnu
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
    *.a) [ -e "$argument" ] || : > "$argument" ;;
    -o?*) : > "${argument#-o}" ;;
  esac
  previous="$argument"
done
case "$*" in *--version*|*-v*) echo "gcc (stub) 13.0.0" ;; esac
STUB
cat > "$stubs/pkg-config" <<'STUB'
#!/bin/sh
case "$*" in
  *--version*) echo "1.8.0" ;;
  *--modversion*) echo "99.0.0" ;;
esac
STUB
chmod +x "$stubs/stub" "$stubs/pkg-config"
for tool in gcc g++ ar ranlib; do ln -s stub "$stubs/x86_64-linux-gnu-$tool"; done
PATH="$stubs:$PATH" PKG_CONFIG="$stubs/pkg-config" PKG_CONFIG_ALLOW_CROSS=1 \
  CC_x86_64_unknown_linux_gnu="$stubs/x86_64-linux-gnu-gcc" AR_x86_64_unknown_linux_gnu="$stubs/x86_64-linux-gnu-ar" \
  CXX_x86_64_unknown_linux_gnu="$stubs/x86_64-linux-gnu-g++" \
  CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/src-tauri/target/linux-check}" \
  cargo check --locked --manifest-path "$root/src-tauri/Cargo.toml" \
  --target x86_64-unknown-linux-gnu --lib --tests "$@"
