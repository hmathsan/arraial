# design-01 — Game design

> Rascunho com as ideias já levantadas. Será detalhado com o usuário depois do core (core-11). Nada aqui autoriza implementação.

## Goal
Definir o que o player faz, por que continua jogando e como a cidade evolui, em um jogo cozy que não seja isento de pontos negativos.

## Needs
- core-11.

## Decisão que vem antes das outras
- ⚠️ **Escravidão e povos indígenas:** o tema do jogo é a própria colonização do Brasil, então o silêncio também seria uma posição. O usuário precisa decidir como o jogo trata os dois assuntos. A resposta muda moradores, economia, narrativa e talvez a ambientação.

## Behavior
Ideias trazidas pelo usuário em 2026-12-23:

**Loop**, com referência em Town to City:
1. Os primeiros navegantes chegam e vivem em acampamentos ou casas simples.
2. Novos moradores chegam e trazem a arquitetura portuguesa.
3. Os moradores têm filhos, e a infraestrutura precisa sustentar a população.
4. Arquitetura e materiais evoluem juntos, até cidades maiores.

Pequenos marcos liberam novos moradores, construções e decorações. Os moradores fazem pedidos. O ponto de chegada na água tem o papel da estação de trem de Town to City.

**Propriedades que crescem por adições**, com referência em Manor Lords: uma fazenda começa pela sede, ganha áreas de plantio e depois armazéns, sempre ligados a ela.

**Clima** (ideia de 2026-12-24): ventos variados e tempestades. O core já entrega o vento em quatro forças, da calmaria à tempestade (core-12).

**Obra** (ideia de 2026-12-24): o player marca o espaço e, em vez da casa pronta, aparece no chão uma zona de construção, com madeiras de apoio e um esqueleto provisório. Quando houver NPCs, os construtores chegam e erguem a casa, e dá para vê-la subir de baixo para cima até ficar pronta. O core já monta a casa de baixo para cima, comandada por um progresso de 0 a 100% (core-07); falta o resto.

**Tipos de Construção previstos:** acampamento, fazenda e sobrado, depois da casa térrea.

## Edge cases
- A definir com o loop.

## Tuning knobs
- A definir com o loop.

## Open defaults
- ⚠️ **Readaptação:** é livre e imediata, ou tem custo, espera ou incômodo para o morador?
- ⚠️ **Pontos negativos:** quais existem em um jogo cozy? Alguém pode ir embora? Existe como perder?
- ⚠️ **Progressão histórica:** quais Épocas existem, que período cobrem e o que muda em cada uma? Casas antigas evoluem sozinhas?
- ⚠️ **Economia:** há dinheiro ou recursos, ou só marcos e pedidos?
- ⚠️ **Moradores:** são indivíduos com nome e família ou uma população geral?
- ⚠️ **Obra:** quanto tempo leva, o que acontece sem construtores livres e se mudar uma casa pronta também vira obra?
- ⚠️ **Fazendas:** como as adições são marcadas e o que cada uma produz?
- ⚠️ **Tempo:** o ciclo de dia e noite corre sozinho? Em que ritmo? Há estações?
- ⚠️ **Clima:** o que muda o vento e traz uma tempestade? Ela tem chuva e raios? É só visual ou afeta a cidade e os moradores?
- ⚠️ **Controle sobre a casa:** o que o player escolhe à mão além de "outra versão"?
- ⚠️ **Outras câmeras:** só maquete, ou também um passeio na altura da rua?
- ⚠️ **Escultura do terreno:** entra no jogo, e com que limite?

## Acceptance criteria

**Verifiable**
- Nenhum ⚠️ em aberto; novos termos estão no `GLOSSARY.md`; as specs de jogo derivadas estão no `status.html`.

**Playtest**
- O usuário lê o documento e reconhece o jogo que quer fazer.
