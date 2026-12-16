# Painel PipeWire

Uma janela para o PipeWire, o servidor de som do Linux. Feita em Rust com egui.

- **Geral**: estado do servidor, buffer e frequência (temporários ou permanentes)
- **Aparelhos**: volume, sem som, aparelho predefinido e modo de cada placa
- **Programas**: volume e saída de cada programa
- **Ligações**: ligar e desligar canais entre aparelhos
- **Desempenho**: carga em tempo real e cortes no som (xruns)

O projeto inclui um segundo programa, um painel para usar o GT-1000 no Linux.

## Abrir

Precisa do Rust e de um sistema com PipeWire, com os comandos `pactl`, `pw-metadata`,
`pw-link` e `pw-top`. O painel do GT-1000 usa também `amidi` e `pacat`.

```sh
cargo run --release --bin painel-pipewire
cargo run --release --bin gt1000-linux-settings
```

## Estado

Versão inicial. A leitura do estado foi verificada no Linux Mint 22.3 com PipeWire 1.0.5.
Os botões que mudam definições ainda não foram testados.
No painel do GT-1000, os pares de canais MAIN (1–2), DRY (3–4) e SUB (5–6) são uma estimativa.

Projeto independente, sem ligação à Roland, à BOSS ou ao projeto PipeWire.
