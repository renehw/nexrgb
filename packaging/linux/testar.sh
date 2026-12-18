#!/usr/bin/env bash
# Tests the AppImage in dist/ inside a throwaway Ubuntu 24.04: no network, no OpenRGB installed and no
# access to this computer's lights (the bundled OpenRGB uses simulated devices). Only needs Docker.
set -euo pipefail
cd "$(dirname "$0")/../.."

if [[ ${NEXRGB_CAIXA:-} != 1 ]]; then
  tag=nexrgb-teste-appimage
  docker build -q -t $tag - >/dev/null <<'D'
FROM ubuntu:24.04
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -qq --no-install-recommends \
  bash procps python3 xvfb xauth xdotool imagemagick fontconfig mesa-vulkan-drivers libgl1-mesa-dri libegl1 libgl1 \
  libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6 libxrandr2 \
  openbox wmctrl dbus python3-gi >/dev/null
D
  mkdir -p target/teste
  exec docker run --rm --init --network none -e NEXRGB_CAIXA=1 -v "$PWD/dist:/dist:ro" \
    -v "$PWD/packaging/linux:/teste:ro" -v "$PWD/target/teste:/saida" $tag bash /teste/testar.sh
fi

# ---------- inside the box ----------
# No locale at all, so the app falls back to English whatever the host or CI runner uses.
unset LANG LC_ALL LC_MESSAGES LC_CTYPE LANGUAGE
trap 'chown -R "$(stat -c %u:%g /saida)" /saida' EXIT
fail() { echo "FALHOU: $*" >&2; cat /tmp/nexrgb.log >&2 || true; exit 1; }
# espera <seconds> <description> <command...>: carries on as soon as it succeeds.
espera() {
  local end=$((SECONDS + $1)) what=$2; shift 2
  until "$@"; do ((SECONDS < end)) || fail "demorou: $what"; sleep 0.2; done
}
openrgb_aberto() { pgrep -x OpenRGB >/dev/null; }
openrgb_fechado() { ! openrgb_aberto; }
nexrgb_fechado() { ! kill -0 "$nexrgb" 2>/dev/null; }

files=(/dist/*-linux-x86_64.AppImage)
[[ ${#files[@]} == 1 ]] || fail "deixe um só AppImage em dist/ (achei ${#files[@]})"
cp "${files[0]}" /tmp/NexRGB.AppImage && chmod +x /tmp/NexRGB.AppImage
[[ ! -e /dev/hidraw0 && ! -e /dev/i2c-0 && ! -e /dev/bus/usb ]] || fail "a caixa enxerga aparelhos de verdade"
! command -v openrgb >/dev/null || fail "a caixa tem um OpenRGB instalado"

export APPIMAGE_EXTRACT_AND_RUN=1 HOME=/tmp/casa XDG_RUNTIME_DIR=/tmp/run XDG_CONFIG_HOME=/tmp/casa/.config
mkdir -p "$XDG_CONFIG_HOME"/{nexrgb,OpenRGB} "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
echo '{"auto_connect": true}' > "$XDG_CONFIG_HOME/nexrgb/projeto.json"
echo '{"DebugDevices": {"devices": [{"type": "motherboard"}, {"type": "dram"}, {"type": "keyboard"}]}}' \
  > "$XDG_CONFIG_HOME/OpenRGB/OpenRGB.json"
Xvfb :9 -screen 0 1280x800x24 >/dev/null 2>&1 &
export DISPLAY=:9
espera 10 "tela virtual" xdotool getdisplaygeometry >/dev/null 2>&1

echo "1. a janela abre e desenha"
timeout 60 /tmp/NexRGB.AppImage --screenshot /saida/janela.png >/tmp/nexrgb.log 2>&1 || fail "não abriu"
[[ -s /saida/janela.png ]] || fail "sem foto"

echo "2. abre o OpenRGB embutido e muda as cores"
(cd /tmp && ./NexRGB.AppImage --appimage-extract 'usr/lib/nexrgb/*' >/dev/null)
/tmp/squashfs-root/usr/lib/nexrgb/openrgb/bin/OpenRGB --version >/tmp/nexrgb.log 2>&1 || fail "o OpenRGB embutido não abre"
/tmp/NexRGB.AppImage >/tmp/nexrgb.log 2>&1 &
nexrgb=$!
espera 30 "OpenRGB embutido abrir" openrgb_aberto
readlink "/proc/$(pgrep -x OpenRGB)/exe" | grep -q '/usr/lib/nexrgb/openrgb/bin/OpenRGB$' || fail "abriu outro OpenRGB"
python3 - <<'P' || fail "as cores não mudaram"
import socket, struct, time
def ask(s, dev, cmd, body=b""):
    s.sendall(b"ORGB" + struct.pack("<III", dev, cmd, len(body)) + body)
    while True:
        h = s.recv(16, socket.MSG_WAITALL)
        _, d, c, n = struct.unpack("<4sIII", h)
        data = s.recv(n, socket.MSG_WAITALL) if n else b""
        if (d, c) == (dev, cmd): return data
end, seen = time.time() + 45, {}
while time.time() < end:
    try:
        with socket.create_connection(("127.0.0.1", 6742), 5) as s:
            s.settimeout(5)
            ask(s, 0, 40, struct.pack("<I", 4))
            n = struct.unpack("<I", ask(s, 0, 0)[:4])[0]
            for i in range(n): seen.setdefault(i, set()).add(ask(s, i, 1, struct.pack("<I", 4)))
        if len(seen) >= 3 and all(len(v) >= 4 for v in seen.values()):
            print(f"   {len(seen)} aparelhos simulados recebendo o efeito")
            raise SystemExit(0)
    except (OSError, struct.error):
        pass
    time.sleep(0.2)
raise SystemExit(1)
P
import -window root /saida/conectado.png

echo "3. ao fechar, não sobra nenhum OpenRGB aberto"
touch "$XDG_RUNTIME_DIR/nexrgb.pedido"
espera 15 "o NexRGB fechar" nexrgb_fechado
openrgb_fechado || fail "o OpenRGB ficou aberto"

echo "4. o botão Liberar acesso instala as regras"
# Everything in the box already runs as administrator: this pkexec just passes the command on.
printf '#!/bin/sh\nexec "$@"\n' > /usr/local/bin/pkexec
printf '#!/bin/sh\necho "$@" >> /tmp/udevadm.log\n' > /usr/local/bin/udevadm
cp /usr/local/bin/udevadm /usr/local/bin/modprobe
chmod +x /usr/local/bin/{pkexec,udevadm,modprobe}
echo '{}' > "$XDG_CONFIG_HOME/nexrgb/projeto.json"
/tmp/NexRGB.AppImage >/tmp/nexrgb.log 2>&1 &
nexrgb=$!
espera 30 "janela" xdotool search --name '^NexRGB$' >/dev/null
rules=/etc/udev/rules.d/60-openrgb.rules
clicar() { # goes down the button's column until it hits
  local y
  for ((y = 60; y < 260; y += 10)); do
    xdotool mousemove "$1" $y click 1; sleep 0.15
    [[ ! -s $rules ]] || return 0
  done
  return 1
}
espera 40 "as regras serem instaladas" clicar "${NEXRGB_TESTE_X:-300}"
espera 10 "recarregar as regras" grep -q '^trigger' /tmp/udevadm.log
grep -q 'TAG+="uaccess"' $rules || fail "regras incompletas"
grep -qx i2c-dev /etc/modules-load.d/openrgb.conf || fail "faltou o módulo das memórias"
import -window root /saida/liberado.png
touch "$XDG_RUNTIME_DIR/nexrgb.pedido"
espera 15 "o NexRGB fechar" nexrgb_fechado

echo "5. sem bandeja no sistema, o X encerra o programa"
openbox >/dev/null 2>&1 &
espera 10 "gerenciador de janelas" wmctrl -m >/dev/null 2>&1
janela() { wmctrl -l | grep -q 'NexRGB$'; }
sem_janela() { ! janela; }
abrir() { /tmp/NexRGB.AppImage "$@" >/tmp/nexrgb.log 2>&1 & nexrgb=$!; }
abrir
espera 30 "janela" janela
wmctrl -c NexRGB
espera 15 "o NexRGB fechar" nexrgb_fechado

echo "6. com bandeja, o X só esconde: as luzes continuam"
DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address)
export DBUS_SESSION_BUS_ADDRESS
bandeja() { python3 /teste/bandeja.py "$@"; }
bandeja servir &
espera 10 "bandeja simulada" dbus-send --session --print-reply --dest=org.kde.StatusNotifierWatcher \
  /StatusNotifierWatcher org.freedesktop.DBus.Peer.Ping >/dev/null 2>&1
echo '{"auto_connect": true}' > "$XDG_CONFIG_HOME/nexrgb/projeto.json"
abrir
espera 30 "janela" janela
espera 30 "OpenRGB embutido abrir" openrgb_aberto
espera 10 "ícone na bandeja" test -s /tmp/bandeja.item
server=$(pgrep -x OpenRGB)
wmctrl -c NexRGB
espera 10 "a janela sumir" sem_janela

echo "7. o clique no ícone e uma segunda abertura trazem a janela de volta"
bandeja clicar
espera 20 "a janela voltar pelo ícone" janela
! nexrgb_fechado || fail "o programa encerrou em vez de ir para a bandeja"
[[ $(pgrep -x OpenRGB) == "$server" ]] || fail "as luzes foram desligadas enquanto a janela estava escondida"
import -window root /saida/reaberto.png
wmctrl -c NexRGB
espera 10 "a janela sumir" sem_janela
first=$nexrgb
abrir
espera 15 "a segunda cópia sair" nexrgb_fechado
nexrgb=$first
espera 20 "a janela voltar pela segunda abertura" janela
! nexrgb_fechado || fail "a primeira cópia fechou"

echo "8. Sair, no menu da bandeja, encerra tudo, com ou sem janela"
# Without a locale the app is in English, so this also covers the detection fallback.
bandeja menu Quit
espera 15 "o NexRGB fechar" nexrgb_fechado
openrgb_fechado || fail "o OpenRGB ficou aberto"
rm /tmp/bandeja.item
# The saved language overrides the system one, so this covers the setting.
echo '{"auto_connect": true, "language": "es"}' > "$XDG_CONFIG_HOME/nexrgb/projeto.json"
abrir --inicio
espera 30 "ícone na bandeja" test -s /tmp/bandeja.item
espera 30 "OpenRGB embutido abrir" openrgb_aberto
sem_janela || fail "o início automático mostrou a janela"
bandeja menu Salir
espera 15 "o NexRGB fechar" nexrgb_fechado
openrgb_fechado || fail "o OpenRGB ficou aberto"
echo "Tudo certo."
