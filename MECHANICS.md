# Painel PipeWire — valores usados

O painel do GT-1000 foi retirado a pedido da pessoa, e com ele os valores lidos do
controlador do Windows. Estes são os valores do Painel PipeWire.

| Valor | Origem |
|---|---|
| Buffer mínimo 32, máximo 2048, normal 1024 | `pw-metadata -n settings 0` neste computador (PipeWire 1.0.5) |
| Frequência normal 48000 Hz | `pw-metadata -n settings 0` neste computador |
| Buffers à escolha: 32 a 8192, potências de 2 | escolha do painel (estimado) |
| Frequências à escolha: 44100 a 192000 Hz | escolha do painel (estimado) |
| Lista de aparelhos atualizada a cada 3 s | escolha do painel (estimado) |
| Atraso = amostras / frequência × 1000 ms | cálculo do painel |
| 0 em `clock.force-quantum` e `clock.force-rate` = automático | definições do PipeWire |
