# core-05 — Lotes

## Goal
Permitir que o player marque onde quer construir, com um gesto simples que já dá pistas do resultado.

## Needs
- core-04.

## Behavior
- O player pinta Células vizinhas para formar um Lote e vê o contorno enquanto pinta.
- Ao confirmar, o Lote recebe um tipo de Construção. No core só existe a casa térrea.
- Um Lote não precisa tocar uma Rua. Se tocar, o lado da Fachada é destacado; se tocar mais de uma, vale a de maior contato.
- Cada Lote recebe uma Construção principal. O que ela não ocupa vira Quintal.
- Lotes podem ser removidos, e suas Células ficam livres.

## Edge cases
- Células que só se tocam pela quina não formam um Lote.
- Não é possível pintar sobre Rua ou sobre outro Lote.
- Um Lote com buraco no meio é aceito, e o buraco segue livre.
- Terreno inclinado é aceito; como a Construção se apoia nele é assunto da core-06.

## Tuning knobs
- Número mínimo e máximo de Células por Lote.
- Desnível máximo aceito.
- Cores e espessura do contorno.

## Open defaults
- ✅ **Lote sem Rua é permitido;** com Rua, a Fachada se volta para ela (the user, 2026-12-23).
- ✅ **Uma Construção principal por Lote,** e a sobra vira Quintal (the user, 2026-12-23).
- ⚠️ **Lote pequeno ou inclinado demais:** a prévia fica vermelha, diz o motivo e não confirma. A alternativa é aceitar e gerar só um Quintal.
- ⚠️ **Editar um Lote pronto:** o player pode acrescentar ou retirar Células, e a Construção se readapta. A alternativa é apagar e refazer.

## Acceptance criteria

**Verifiable**
- Testes: vizinhança por aresta, bloqueio sobre Rua e outro Lote, escolha do lado da Fachada com zero, uma e várias Ruas.
- O contorno de um Lote é um polígono fechado sem autointerseção, inclusive com buraco.

**Playtest**
- Pintar um Lote é claro na primeira tentativa, e dá para prever para onde a casa vai olhar.
