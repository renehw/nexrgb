# Ficha técnica

Como o NexRGB funciona por dentro e os valores escolhidos. Os mesmos números estão em `mechanics.json`.

## Iniciar com o computador

- A opção vem **desligada**: só a pessoa liga. Desligar apaga a entrada.
- Linux: `nexrgb.desktop`, na pasta de início automático da pessoa, com o caminho entre aspas e o argumento
  `--inicio`. Windows: lista "Run" da pessoa. macOS: LaunchAgent.
- O estado mostrado vem do sistema, então desligar nas configurações do sistema vale aqui também.
- Ligar a opção também marca "Conectar sozinho", senão o programa abriria sem acender nada.
- Com `--inicio` o programa vai direto para a bandeja (pode ser desmarcado). Se não houver bandeja em 15 s,
  ou se a opção da bandeja estiver desligada, a janela abre minimizada.
- Se outro programa de luzes também abre junto com o computador, a tela avisa. Ele é reconhecido por ter
  "rgb" no nome. O NexRGB não mexe no arquivo dele.

## Segundo plano

- Fechar no X deixa o programa na bandeja (padrão, pode ser desligado). As luzes não dependem da janela:
  rodam em uma parte separada do programa.
- No Windows e no macOS a janela é escondida. No Linux ela fecha e outra é criada ao voltar, porque no
  Wayland um programa não consegue esconder a própria janela.
- Sem uma bandeja funcionando, fechar no X encerra o programa, para ele não ficar aberto e inalcançável.
- Só uma cópia por vez. Abrir de novo com a primeira na bandeja faz a janela dela voltar; com a janela à
  vista, a antiga devolve as luzes e fecha, e a nova assume. Uma abertura automática nunca toma o lugar.

## Sensores

Lidos por um pacote embutido (`sysinfo`), a cada 0,7 s, com suavização de 0,6 por leitura.

| Sistema | Uso do processador | Temperatura |
|---|---|---|
| Linux | sim | sim (testado: k10temp) |
| macOS | sim (não testado em um Mac) | sensores do chip (não testado em um Mac) |
| Windows | sim (não visto em um Windows real) | só a zona térmica geral; costuma pedir administrador e falta em muitos PCs |

O que foi testado: no Linux, tudo. A versão Windows rodou no Wine (telas, testes, início com o sistema,
uma cópia por vez), mas o Wine não oferece o contador de uso do processador nem a temperatura, então
essas leituras e o som não foram vistos em um Windows real. A versão macOS só foi compilada (chips Apple
e Intel), nunca aberta. O som usa `cpal` nesses dois sistemas e `parec` no Linux.

As luzes dependem do OpenRGB nos três sistemas. Ele é procurado primeiro dentro do pacote do NexRGB, depois
na pasta de programas (Windows e macOS) e no PATH.

Sem temperatura, o efeito usa `35 + 50 × uso` °C, o mesmo intervalo de 35 a 85 °C das suas cores.

## Valores escolhidos

Escolhidos por nós: quadros por segundo (30, de 10 a 60), os 17 efeitos e suas fórmulas, o mapa de
320 × 180, as 10 faixas de som de 55 a 8000 Hz e os tempos de espera.
