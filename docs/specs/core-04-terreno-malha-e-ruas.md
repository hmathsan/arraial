# core-04 — Terreno, Malha e ruas

## Goal
Dar ao player um terreno com colinas suaves e uma Malha irregular sobre a qual ele traça Ruas de aparência natural.

## Needs
- core-02.

## Behavior
- Cada mapa nasce de uma seed, com colinas suaves e uma Malha que cobre todo o terreno.
- A Malha é formada por Células irregulares de quatro lados. Ela aparece só enquanto o player constrói.
- O player traça uma Rua arrastando pela Malha, vê uma prévia e confirma ao soltar. Também pode apagar trechos.
- Onde ainda não há nada construído, a Malha relaxa de leve em direção à Rua, e as Células próximas acompanham sua curva. Onde já há algo construído, nada se move.
- A Rua acompanha o relevo e suaviza o terreno sob ela.

## Edge cases
- Relaxar a Malha nunca pode gerar Célula virada do avesso, côncava ou estreita demais. Se fosse gerar, ela relaxa menos.
- Traçado que sai do mapa para na borda.
- Encontros de três ou mais Ruas formam um largo sem buracos nem sobreposição.
- Fora do escopo: escultura do terreno pelo player, pontes e água (core-08).

## Tuning knobs
- Tamanho médio da Célula (ponto de partida: 4 m, como no protótipo) e irregularidade.
- Força e alcance do relaxamento.
- Altura e suavidade das colinas.
- Inclinação máxima de uma Rua.

## Open defaults
- ✅ **Malha híbrida:** criada com o mapa, relaxa só onde não há nada construído (the user, 2026-12-23).
- ✅ **Colinas suaves desde a primeira versão;** escultura do terreno fica para depois (the user, 2026-12-23).
- ✅ **Mapa de desenvolvimento:** 128 × 128 m (the user, 2026-12-23).
- ✅ **O que a Rua ocupa:** fileiras de Células inteiras, como no protótipo. Rua e Lote usam o mesmo gesto e não sobram faixas de terreno sem dono (the user, 2026-12-23).
- ✅ **Tipos de Rua:** só terra batida no core. Pedra (pé de moleque) entra com as Épocas, no game design (the user, 2026-12-23).
- ✅ **Desenho da Malha:** orgânico, no estilo Townscaper: triângulos fundidos em quadriláteros, divididos e relaxados. Alguns cantos juntam 3, 5 ou 6 Células (the user, 2026-12-23).

## Acceptance criteria

**Verifiable**
- Teste com muitas seeds: toda Célula é convexa, tem quatro lados e área dentro dos limites, antes e depois de traçar Ruas.
- Células vizinhas compartilham exatamente a mesma aresta.
- Células com algo construído não mudam ao traçar uma Rua ao lado.
- A mesma seed e a mesma sequência de ações geram o mesmo mapa. A ordem importa, porque a Malha só relaxa onde ainda não há nada construído.

**Playtest**
- Traçar uma Rua em curva é fácil e o resultado parece natural, não quadriculado.

## Result
**2026-12-23: construída.** Playtest aprovado pelo usuário no mesmo dia. A lógica fica em `crates/arraial_map` (sem câmera nem render), a ferramenta em `crates/arraial/src/builder.rs` e os knobs em `assets/config/map.ron`.

**Ver:** `cargo run --release` abre o mapa vazio, que passou a ser a cena padrão. `-- --scene streets` abre o mesmo mapa com quatro Ruas prontas.
- **B** liga e desliga a construção, e com ela a Malha.
- **Arrastar com o botão esquerdo** traça uma Rua. Voltar sobre os próprios passos desfaz.
- **Shift + arrastar** apaga. **Esc** cancela.
- Trocar `seed` em `map.ron` com o jogo aberto cria outro mapa.

**Verificado:** todos os critérios de teste acima, em 9 testes novos de `arraial_map` e 2 de `arraial`.
- 100 seeds com 8 Ruas aleatórias cada: toda Célula fica convexa, com pelo menos 1,6 m de largura e área entre 5,6 e 35 m². Nas Malhas novas, a mediana é de 14 m² e 3,35 m de largura. Os extremos dos knobs também passam.
- Refazer só as áreas mudadas dá os mesmos voxels que refazer o mapa inteiro a partir das ações.
- Traçar, ver a prévia, confirmar e apagar foram vistos no jogo, em imagens de duas seeds.

**Teste intermitente da core-03:** `comodo_fica_escuro_ate_abrir_uma_parede` às vezes falha por pouco (111 a 112,3, com o limite em 112,6). Falhou em 2 de 3 rodadas no commit anterior à core-04 e em 3 de 3 rodadas isoladas depois dela, mas passou na última rodada completa. Não foi alterado.

**Medição** (cena `streets`, RTX 5070, Vulkan, 1920×1080, release, rodada válida): GPU com mediana de **1,25 ms** e p95 de 1,75 ms, com a meta em 2,7 ms. A cena tem 252.898 faces, 26 MiB de malhas e 116 mil pontos de luz.
- **Confirmar uma Rua que atravessa o mapa trava um quadro por 62 a 73 ms** (medido no jogo durante a core-05, com a máquina livre, em 4 de 4 Ruas longas). Só 15 ms são do mapa (1,5 ms para a Malha e 13 ms para os voxels); o resto, ainda não separado, é refazer as malhas e a luz. A core-07 pede no máximo 8 ms por quadro ao arrastar: lá será preciso dividir isso em vários quadros.
- A prévia custa cerca de 5 ms, só nos quadros em que o traçado entra em outra Célula.

**Como funciona**
- Uma rede de triângulos é fundida ao acaso em quadriláteros, cada um é dividido em quatro, e tudo relaxa até ficar mais quadrado. Um canto só se move se todas as Células em volta continuarem válidas; senão anda menos.
- Ao traçar, as arestas que a Rua atravessa se alinham à curva suave do traçado. O efeito diminui com a distância.
- A altura da Rua é o meio-termo entre só cortar e só aterrar o relevo, respeitando a inclinação máxima. Ela depende das Ruas que existem, não da ordem.

**Escolhas que a spec não definia**
- **Beira de grama:** (desde a core-06, o canto que a Rua não usa é do Lote ao lado) a Rua é dona das Células inteiras, mas a terra batida é uma faixa de 3,2 m pelo meio delas (`street_width`). Com a Célula toda pintada, uma Rua em diagonal parecia uma escada de blocos.
- **Inclinação máxima:** nenhum traçado é recusado; o terreno é cortado e aterrado até caber no limite.
- **Uma Rua pronta conta como algo construído:** a próxima não a move.
- **Apagar** devolve o relevo, mas a Malha continua como relaxou.

**Limites conhecidos**
- As colinas vão até 6 m, porque a cópia da luz indireta cobre 12,4 m de altura. Uma casa térrea no topo ainda cabe; um sobrado não.
- O terreno de uma Célula construída ao lado de uma Rua nova pode subir ou descer nos cantos que as duas dividem. A posição da Célula não muda. Como a casa reage é assunto da core-06 e da core-07.
