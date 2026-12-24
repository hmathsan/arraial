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
- ✅ **Lote pequeno, grande ou inclinado demais:** a prévia fica vermelha, diz o motivo e não confirma (the user, 2026-12-23).
- ✅ **Editar um Lote pronto:** o player pode acrescentar ou retirar Células, e a Construção se readapta (the user, 2026-12-23).

## Acceptance criteria

**Verifiable**
- Testes: vizinhança por aresta, bloqueio sobre Rua e outro Lote, escolha do lado da Fachada com zero, uma e várias Ruas.
- O contorno de um Lote é um polígono fechado sem autointerseção, inclusive com buraco.

**Playtest**
- Pintar um Lote é claro na primeira tentativa, e dá para prever para onde a casa vai olhar.

## Result
**2026-12-23: construída.** Playtest aprovado pelo usuário em 2026-12-24. A lógica fica em `crates/arraial_map/src/lot.rs`, o contorno em `grid.rs`, a ferramenta em `crates/arraial/src/builder.rs` e os knobs em `assets/config/lot.ron`.

**Ver:** `cargo run --release` abre o mapa vazio. `-- --scene lots` abre as Ruas da core-04 com seis Lotes prontos.
- **B** liga a construção e **Tab** troca entre Rua e Lote.
- **Arrastar** pinta um Lote novo. Se começar dentro de um Lote, aumenta esse Lote.
- **Shift + arrastar** retira Células do primeiro Lote que o traço tocar. **Delete** remove o Lote sob o cursor. **Esc** cancela.
- O lado da Fachada aparece em azul, com uma seta para onde a casa vai olhar.

**Verificado:** 5 testes novos em `arraial_map` e 1 em `arraial`.
- Rua, outro Lote e Células separadas ou só unidas pela quina são recusados, e nada muda no mapa.
- Em 100 seeds, com Lotes de 1 a 150 Células, o contorno é sempre fechado e simples, inclusive com buraco e com Células que só se tocam pela quina.
- Fachada: nenhuma sem Rua. Ao lado de uma Rua reta em 100 ângulos, ela olha para a Rua e reúne em média 98% das arestas em contato. Em 200 esquinas, vale sempre a Rua de maior contato.
- Refazer o mapa a partir das ações, com Lotes no meio das Ruas, dá o mesmo resultado.
- Vistos no jogo, em imagens: pintar, aumentar, remover, um Lote em anel, a Fachada mudando na prévia de uma Rua e as recusas por tamanho e por partir o Lote. Retirar Células com sucesso e a recusa por desnível só passaram nos testes. Confirmar um Lote deixa um quadro em cerca de 4 ms, contra 2 ms em repouso.

**Como funciona**
- Uma ação só, "as Células deste Lote passam a ser estas", cobre criar, aumentar, reduzir e remover. O Lote mantém o mesmo número ao ser editado, para a casa conservar a identidade na core-07.
- Tamanho e desnível só são conferidos ao confirmar. Mudar esses knobs não apaga Lotes prontos.
- A Fachada nunca é guardada: sai do mapa a cada vez, e já muda na prévia de uma Rua nova.

**Escolhas que a spec não definia**
- **Limites:** de 2 a 40 Células e até 3 m de desnível. Em Lotes sorteados no mapa padrão, passam 95% dos de 12 Células, 72% dos de 24 e 40% dos de 40.
- **Pintar por cima de Rua ou de outro Lote** pula essas Células, e o que fica do outro lado não entra.
- **"Mais de uma Rua"** se decide pela direção: as arestas viradas para o mesmo lado, com até 45 graus de diferença, somam seus metros. Assim uma diagonal é um lado só e uma esquina são dois.
- **O contorno dos Lotes aparece mesmo fora da construção,** porque ainda não há casa. Sai na core-06.

**Limites conhecidos**
- Os motivos de recusa não têm acentos nem dizem "Células": a fonte padrão do Bevy só tem ASCII. Uma fonte própria fica para a interface.
- Remover o Lote mais novo libera o número dele para o próximo. Se a core-06 usar o número como seed da casa, as duas sairão iguais.
- Uma Rua traçada sobre um Lote pula as Células dele. A regra final é um ⚠️ da core-07.
