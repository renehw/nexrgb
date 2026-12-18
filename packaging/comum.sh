# Partes comuns dos pacotes de Linux e macOS. Usado com `source`, a partir da pasta do Cargo.toml.
set -euo pipefail
source packaging/versoes.env
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

# baixar <url> <arquivo> <sha256>: guarda em target/baixados e confere sempre.
baixar() {
  local file="target/baixados/$2"
  mkdir -p target/baixados
  if [[ ! -f $file || $(sha256 "$file") != "$3" ]]; then
    curl -fsSL --retry 3 "$1/$2" -o "$file.parte"
    [[ $(sha256 "$file.parte") == "$3" ]] || { echo "SHA-256 não confere: $2" >&2; return 1; }
    mv "$file.parte" "$file"
  fi
  echo "$file"
}
