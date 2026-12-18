# NexRGB

Programa para controlar os LEDs do PC: placa-mãe, memórias, teclado, fitas e ventoinhas.
Feito em Rust, sem conta, sem internet e sem coleta de dados.

## O que ele faz

- **Mapa:** posicione cada aparelho onde ele fica de verdade, e o efeito atravessa todos juntos.
- **Efeitos:** 17 efeitos, todos liberados. Alguns reagem ao som, ao uso e à temperatura do processador.
- **Aparelhos:** brilho, efeito, cor e número de LEDs de cada um.
- **Pintar LEDs:** uma cor fixa para cada LED ou tecla.
- **Cenas:** guarde um visual e volte a ele com um clique.
- **Segundo plano:** ao fechar no X, continua na bandeja do sistema, com as luzes acesas. Dá para desligar em
  Ajustes; para encerrar de vez, use Sair no menu do ícone.
- **Ajustes:** abrir junto com o computador, conectar sozinho, quadros por segundo e sensores.

## Instalar

O NexRGB usa o [OpenRGB](https://openrgb.org) para falar com as luzes. **Ele já vem dentro dos três
pacotes**: não há nada a instalar à parte.

| Sistema | Arquivo | Precisa de |
|---|---|---|
| Linux | `NexRGB-<versão>-linux-x86_64.AppImage` | Ubuntu 24.04, Debian 13, Fedora 40 ou mais novos (glibc 2.39) |
| Windows | `NexRGB-<versão>-windows-x64.exe` (instalador) | Windows 10 (1809) ou mais novo, 64 bits |
| macOS | `NexRGB-<versão>-macos-arm64.dmg` (chips Apple) ou `-intel.dmg` | macOS 15 ou mais novo |

Antes de abrir, **feche outros programas de luzes** e desligue o início automático
deles. Dois programas ao mesmo tempo disputam os LEDs. Depois, clique em **Conectar às luzes**.

### Linux

1. Torne o arquivo executável (Propriedades > Permissões, ou `chmod +x NexRGB-*.AppImage`) e abra-o.
2. Se aparecer **Liberar acesso**, clique e digite a senha de administrador. É uma vez só: instala as
   regras do OpenRGB em `/etc/udev/rules.d/60-openrgb.rules` e carrega o módulo `i2c-dev`, usado pelas
   memórias. Se algum aparelho ainda faltar, reinicie o computador.

### Windows

- O instalador não tem assinatura digital. Se o SmartScreen avisar, clique em "Mais informações" e em
  "Executar assim mesmo".
- **Memórias RAM e algumas placas-mãe** só aparecem com o [PawnIO](https://pawnio.eu) instalado e o NexRGB
  aberto como administrador. Teclados, mouses, fitas e controladoras USB não precisam disso.

### macOS

O programa não é assinado com uma conta da Apple, então o macOS bloqueia a primeira abertura. Arraste o
NexRGB para Aplicativos, tente abrir e depois vá em Ajustes do Sistema > Privacidade e Segurança > "Abrir
Mesmo Assim". Se ele abrir mas não conectar, rode isto no Terminal:

```sh
xattr -dr com.apple.quarantine /Applications/NexRGB.app
```

## Situação em cada sistema

| | Linux | Windows | macOS |
|---|---|---|---|
| Pacote | testado no CachyOS (KDE, Wayland) e em uma caixa com Ubuntu 24.04 | instala e abre em uma máquina do GitHub (Windows Server 2025) | gerado e aberto em Macs do GitHub (chip Apple e Intel); instalar pelo .dmg não foi testado |
| OpenRGB embutido | testado com LEDs reais | abre; conexão com LEDs não testada | não confirmado |
| Uso do processador | testado | não confirmado em um Windows real | não confirmado |
| Bandeja do sistema | testado | não confirmado | não confirmado |
| Temperatura | testado | falta em muitos PCs; às vezes exige abrir como administrador | não confirmado |
| Efeitos de som | usa o comando `parec` | não confirmado | não confirmado |

O envio de cores foi confirmado em LEDs reais só no Linux. Sem leitura de temperatura, o efeito
Temperatura acompanha o uso do processador.

## Gerar os pacotes

### Os três de uma vez, no GitHub

O arquivo `.github/workflows/pacotes.yml` gera tudo em máquinas do GitHub, sem precisar de um Mac ou de um
Windows. O repositório deve ter **esta pasta** (a do `Cargo.toml`) como raiz.

- **Para testar:** aba Actions > Pacotes > Run workflow. Os arquivos ficam no fim da página da execução.
- **Para lançar:** ajuste `version` no `Cargo.toml` e rode `cargo build`, para atualizar o `Cargo.lock`.
  Envie os dois e depois a tag com o mesmo número (`git tag v0.1.0 && git push origin v0.1.0`). Isso cria
  um rascunho de lançamento com os quatro pacotes e o código-fonte do OpenRGB, que só fica público quando você o publicar.

### Um de cada vez, no seu computador

Cada pacote é feito no próprio sistema e sai em `dist/`:

| Sistema | Comando | Precisa de |
|---|---|---|
| Linux | `packaging/linux/appimage.sh` | só o Docker |
| Windows | `powershell -ExecutionPolicy Bypass -File packaging\windows\instalador.ps1` | Rust, Ferramentas de Build do Visual Studio (C++) e [Inno Setup 6](https://jrsoftware.org/isdl.php) |
| macOS | `packaging/macos/dmg.sh` | Rust e `xcode-select --install` |

`packaging/linux/testar.sh` testa o AppImage em uma caixa isolada, com aparelhos simulados.

Para trocar a versão do OpenRGB, mude o endereço, a tag, o commit e os códigos SHA-256 em `packaging/versoes.env` e a
versão citada em `packaging/licencas/LEIA-ME.txt`. A licença dele (GPL) exige indicar o código-fonte exato.

## Como compilar só o programa

Serve para desenvolver. Assim o OpenRGB **não** vem junto: instale-o pelo sistema ou por
[openrgb.org](https://openrgb.org).

Você precisa do **Rust 1.96 ou mais novo** ([rustup.rs](https://rustup.rs)) e de internet na primeira vez,
para baixar os pacotes. O leitor de sensores vem junto: não há nada a instalar à parte para ele.

| Sistema | Instale também |
|---|---|
| Linux | um compilador C (`gcc` ou `clang`); para os efeitos de som, o `parec` (pacote `libpulse` ou `pulseaudio-utils`) |
| Windows | "Desenvolvimento para desktop com C++", das Ferramentas de Build do Visual Studio |
| macOS | as ferramentas de linha de comando: `xcode-select --install` |

Abra um terminal nesta pasta, a que contém o `Cargo.toml`, e rode:

```sh
cargo build --release
```

O programa pronto fica em:

- Linux e macOS: `target/release/nexrgb`
- Windows: `target\release\nexrgb.exe`

Para compilar e abrir de uma vez:

```sh
cargo run --release
```

## Testes

```sh
cargo test
```

Alguns testes aparecem como ignorados de propósito: eles exigem um OpenRGB isolado ou mexem no início
automático do sistema. Não os rode no seu PC do dia a dia.

## Opções de abertura

| Opção | Para que serve |
|---|---|
| `--tela <nome>` | abre em `mapa`, `efeitos`, `aparelhos`, `pintar`, `cenas` ou `ajustes` |
| `--porta <número>` | usa um OpenRGB que já está escutando em outra porta (o normal é 6742) |
| `--screenshot <arquivo.png>` | salva uma foto da janela e fecha, sem mexer nas luzes; os números dos sensores são de exemplo |
| `--inicio` | usada pelo sistema ao ligar o computador |

## Onde ficam seus ajustes

- Linux: `~/.config/nexrgb/projeto.json`
- Windows: `%APPDATA%\nexrgb\projeto.json`
- macOS: `~/Library/Application Support/nexrgb/projeto.json`

Para levar suas cenas e ajustes para outra instalação, copie esse arquivo com o NexRGB fechado.

## Problemas comuns

- **"Outro programa de luzes está aberto":** feche o outro programa e clique em Conectar.
- **"O OpenRGB já está aberto, mas sem aceitar conexões":** feche o OpenRGB; o NexRGB o abre do jeito certo.
- **Parte da fita ou ventoinha fica apagada:** em Aparelhos, aumente "LEDs ligados".
- **Não abre mais junto com o computador:** se você moveu ou apagou o programa, abra-o uma vez no lugar
  novo. Se não bastar, desmarque e marque a opção em Ajustes.
- **As luzes param ao fechar a janela:** marque em Ajustes "Ao fechar a janela no X, continuar na bandeja do
  sistema". No GNOME, a bandeja só existe com a extensão AppIndicator; sem ela, fechar encerra o programa.
- **Fechei a janela e o programa sumiu:** ele está na bandeja, perto do relógio. No Windows 11, talvez dentro
  da setinha "^". Abrir o NexRGB de novo também traz a janela de volta.

As regras de funcionamento e os valores escolhidos estão em `MECHANICS.md`.
