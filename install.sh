#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# bluetJavi · instalador
# Uso: ./install.sh            → instala la app en el sistema (usuario)
#      ./install.sh --uninstall → elimina binario y acceso directo
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
APPS_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
APP_NAME="bluetJavi"
DESKTOP_FILE="$APPS_DIR/bluetjavi.desktop"
ICON_FILE="$ICON_DIR/bluetjavi.svg"

BOLD=$'\033[1m'; DIM=$'\033[2m'; ACCENT=$'\033[36m'; OK=$'\033[32m'; WARN=$'\033[33m'; ERR=$'\033[31m'; RESET=$'\033[0m'
info() { echo "${ACCENT}▸${RESET} $*"; }
ok()   { echo "${OK}✔${RESET} $*"; }
warn() { echo "${WARN}!${RESET} $*"; }
die()  { echo "${ERR}✘${RESET} $*" >&2; exit 1; }
ask()  { local r; read -rp "$1 [s/N] " r || true; [[ "$r" =~ ^[sSyY] ]]; }

echo
echo "${BOLD}  bluetJavi${RESET} ${DIM}· gestor de dispositivos Bluetooth${RESET}"
echo

# ── desinstalación ───────────────────────────────────────────────────────────
if [[ "${1:-}" == "--uninstall" ]]; then
    info "Desinstalando bluetJavi…"
    pkill -x "$APP_NAME" 2>/dev/null || true
    rm -f "$BIN_DIR/$APP_NAME" "$DESKTOP_FILE" "$ICON_FILE"
    rm -f "$ICON_DIR/bluetjavi.png"
    command -v update-desktop-database >/dev/null && update-desktop-database "$APPS_DIR" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
    ok "bluetJavi desinstalado."
    exit 0
fi

# ── requisitos ───────────────────────────────────────────────────────────────
command -v cargo >/dev/null || die "Falta Rust/cargo. Instálalo desde https://rustup.rs"
command -v bluetoothctl >/dev/null || warn "bluetoothctl (BlueZ) no encontrado. La app necesita bluetoothctl para gestionar dispositivos Bluetooth."

if command -v pkg-config >/dev/null; then
    missing=0
    for lib in fontconfig xkbcommon-x11; do
        pkg-config --exists "$lib" 2>/dev/null || missing=1
    done
    if [[ $missing -ne 0 ]]; then
        warn "Pueden faltar dependencias de compilación (fontconfig, libxkbcommon)."
        cmd=""
        if command -v pacman >/dev/null; then
            cmd="sudo pacman -S --needed fontconfig libxkbcommon pkgconf"
        elif command -v apt-get >/dev/null; then
            cmd="sudo apt-get install -y pkg-config libfontconfig1-dev libxkbcommon-x11-dev"
        elif command -v dnf >/dev/null; then
            cmd="sudo dnf install -y pkgconf-pkg-config fontconfig-devel libxkbcommon-x11-devel"
        fi
        if [[ -n "$cmd" ]] && ask "¿Instalarlas ahora? ($cmd)"; then
            eval "$cmd"
        else
            warn "Continuando de todos modos (si ya compiló antes, puede funcionar)."
        fi
    fi
fi

ok "Rust $(cargo --version | cut -d' ' -f2)"

# ── compilación ──────────────────────────────────────────────────────────────
info "Compilando bluetJavi (release, puede tardar un poco la primera vez)…"
(cd "$ROOT" && cargo build --release -p bluetJavi)
ok "Compilación completada"

# ── instalación ──────────────────────────────────────────────────────────────
mkdir -p "$BIN_DIR" "$APPS_DIR" "$ICON_DIR"

cp "$ROOT/target/release/bluetJavi" "$BIN_DIR/$APP_NAME.new"
mv -f "$BIN_DIR/$APP_NAME.new" "$BIN_DIR/$APP_NAME"
chmod +x "$BIN_DIR/$APP_NAME"
ok "Binario instalado: $BIN_DIR/$APP_NAME"

# icono SVG simple (señal Bluetooth)
cat > "$ICON_FILE" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#2c3a4a"/>
      <stop offset="100%" stop-color="#161c24"/>
    </linearGradient>
  </defs>
  <rect x="16" y="16" width="224" height="224" rx="48" fill="url(#bg)"/>
  <g fill="none" stroke-linecap="round">
    <path d="M72 128 A78 78 0 0 1 184 128" stroke="#3a4a5a" stroke-width="12"/>
    <path d="M92 148 A50 50 0 0 1 164 148" stroke="#3a4a5a" stroke-width="12"/>
    <path d="M112 168 A22 22 0 0 1 144 168" stroke="#3a4a5a" stroke-width="12"/>
    <path d="M72 128 A78 78 0 0 1 184 128" stroke="#f59646" stroke-width="12" stroke-dasharray="120 200"/>
    <path d="M92 148 A50 50 0 0 1 164 148" stroke="#f59646" stroke-width="12" stroke-dasharray="80 140"/>
    <path d="M112 168 A22 22 0 0 1 144 168" stroke="#f59646" stroke-width="12" stroke-dasharray="35 80"/>
  </g>
  <circle cx="128" cy="188" r="10" fill="#f59646"/>
  <text x="128" y="224" font-family="monospace" font-size="22" font-weight="700" fill="#9aa3ae" text-anchor="middle" letter-spacing="3">WIFIJAVI</text>
</svg>
SVG
ok "Icono instalado: $ICON_FILE"

cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=bluetJavi
GenericName=Gestor Bluetooth
Comment=Gestor de dispositivos Bluetooth (emparejar, conectar y olvidar)
Exec=$BIN_DIR/$APP_NAME
Icon=bluetjavi
Terminal=false
Categories=Network;Settings;Utility;
keywords=bluetooth;bluez;dispositivos;auriculares;
StartupNotify=true
EOF
ok "Acceso directo creado: $DESKTOP_FILE"

command -v update-desktop-database >/dev/null && update-desktop-database "$APPS_DIR" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

# ── PATH ─────────────────────────────────────────────────────────────────────
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) warn "$BIN_DIR no está en tu PATH. Añade esto a tu shell:" 
       echo "   ${DIM}export PATH=\"\$HOME/.local/bin:\$PATH\"${RESET}" ;;
esac

echo
ok "bluetJavi instalado. Búscalo en tu lanzador como «bluetJavi»."
echo "   ${DIM}Binario: $BIN_DIR/$APP_NAME${RESET}"

if ask "¿Abrir bluetJavi ahora?"; then
    nohup "$BIN_DIR/$APP_NAME" >/dev/null 2>&1 &
    disown || true
    ok "bluetJavi abierto"
fi
