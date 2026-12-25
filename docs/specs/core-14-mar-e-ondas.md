# core-14 — Mar com ondas na praia

## Goal
Fazer o mar parecer vivo: quem olha para ele vê ondas baixas chegarem, desabarem na areia em espuma branca e recuarem, tudo em voxels.

## Needs
- core-08 (praia, foz e mar parado) e core-12 (ticks, velocidade e vento).
- ADR [0004](../adr/0004-vegetacao-e-agua-andam-no-grid.md).
- Referência visual: `prototypes/ondas-na-praia.html` (abra no navegador), aprovada pelo usuário em 2026-12-24.

## Behavior
O mar usa o relógio de ticks e o vento da core-12. Uma onda passa por quatro momentos:

1. **Ao longe:** faixas baixas, de um voxel de altura, andam em direção à praia. O mar nunca fica liso.
2. **Ao chegar ao raso:** a faixa fica mais lenta, mais alta e com a frente mais íngreme. A crista clareia.
3. **Ao quebrar:** a crista vira voxels brancos, que tombam para a frente e caem uma casa por tick. Cada trecho da onda quebra em um momento um pouco diferente.
4. **Na areia:** a água sobe como uma lâmina fina com espuma na ponta, para e recua. A espuma fica para trás e some aos poucos. A areia molhada escurece e depois seca.

- As ondas chegam em séries, com tamanhos e intervalos variados.
- O vento muda o mar: calmaria, brisa, vento forte e tempestade têm ondas e espuma diferentes, e a passagem é gradual.
- Na foz, a correnteza do rio perde força ao encontrar as ondas, com um pouco de espuma no encontro.

**O que é simulado:** a altura da superfície e os voxels de espuma. O mar é realista na aparência, não na física: não há volume de água, e o nível médio é fixo.

## Edge cases
- A água na areia nunca passa de um limite fixo, nem na tempestade. A Malha termina antes dele.
- O recuo da água não deixa voxels de mar perdidos na areia.
- As ondas não formam uma parede reta de ponta a ponta nem repetem um padrão visível.
- O mar já aparece em movimento ao abrir ou carregar o mapa.
- De longe, a espuma é simplificada, mas as faixas de onda continuam visíveis.
- Fora do escopo: marés, enchentes, ondas grandes, barcos que balançam ou deixam rastro, sons, banho e pesca.

## Tuning knobs
- Altura, comprimento, velocidade e intervalo das ondas em cada estado do vento.
- Profundidade em que a onda cresce e quebra; variação ao longo da praia.
- Quantidade e duração da espuma; até onde a água sobe na areia; tempo para a areia secar.

## Orçamento
A core-12 reserva 0,15 ms de GPU para toda a água. A meta é que rio e mar juntos caibam nesse valor, já que a câmera raramente vê os dois de perto. É uma estimativa, a conferir depois dos números da core-12. Se passar, reduzir primeiro a espuma distante.

## O que já se sabe
Medido em 2026-12-24 no protótipo, fora do jogo. Não há número de GPU.
- **A regra se sustenta.** Em 2 mil ticks, da calmaria à tempestade, a superfície e a espuma nunca andaram mais de uma casa por tick, e a água não passou do limite na areia.
- Em uma praia de 36 m, um tick leva cerca de 8,5 ms em JavaScript na nuvem, com cerca de 127 mil faces na tempestade. No jogo, o mapa de 128 m pede código nativo fora do quadro e menos detalhe longe da praia.

## Open defaults
- ✅ **O mar entra no core, depois da core-12,** e reaproveita o movimento de voxels e o vento (the user, 2026-12-24).
- ✅ **Visual:** ondas não muito altas, que desabam na praia com voxels brancos de espuma, sem simulação complexa (the user, 2026-12-24).
- ✅ **Altura das ondas:** como no protótipo, até 4 voxels (40 cm) na brisa e até 8 (80 cm) na tempestade (the user, 2026-12-24).
- ✅ **Fim do mar:** até o horizonte, sumindo na névoa, com a parte de fora do mapa simplificada (the user, 2026-12-24).
- ✅ **Espuma e avanço das ondas** no estilo do protótipo: a espuma se desfaz em rendas na areia depois que a onda desaba (the user, 2026-12-24).

## Acceptance criteria

**Verifiable**
- Teste: em 10 mil ticks e em todos os estados do vento, nenhum voxel anda mais de uma casa por tick, e a água nunca passa do limite na areia.
- Teste: a mesma seed e o mesmo número de ticks dão o mesmo mar, a 30 ou a 240 quadros por segundo.
- O movimento não põe pedaços na fila de malhas nem religa o reforço da luz indireta.
- O custo é medido pelo protocolo da core-01, também na tempestade, e cabe no orçamento acima.

**Playtest**
- Olhando para o mar, dá para seguir uma onda do fundo até ela quebrar na areia.
- O vaivém da água na praia é calmo e dá vontade de ficar olhando.
