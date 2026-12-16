# Painel PipeWire

Uma janela para o PipeWire, o servidor de som do Linux. Feita em Rust com egui.

- **Geral**: estado do servidor, buffer e frequência (temporários ou permanentes)
- **Aparelhos**: volume, sem som, aparelho predefinido e modo de cada placa
- **Programas**: volume e saída de cada programa
- **Ligações**: ligar e desligar canais entre aparelhos
- **Desempenho**: carga em tempo real e cortes no som (xruns)

As interfaces de áudio USB aparecem quando estão ligadas ao computador e saem da lista
quando são desligadas. A lista atualiza-se a cada 3 segundos.

## Abrir

Precisa do Rust e de um sistema com PipeWire, com os comandos `pactl`, `pw-metadata`,
`pw-link` e `pw-top`.

```sh
cargo run --release
```

## Estado

Versão inicial. A leitura do estado foi verificada no Linux Mint 22.3 com PipeWire 1.0.5.
Os botões que mudam definições ainda não foram testados.

Projeto independente, sem ligação ao projeto PipeWire.
