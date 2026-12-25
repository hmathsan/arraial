# design-01 — Game design

> Rascunho com as ideias já levantadas. Será detalhado com o usuário depois do core (core-11). Nada aqui autoriza implementação.

## Goal
Definir o que o player faz, por que continua jogando e como a cidade evolui, em um jogo cozy que não seja isento de pontos negativos.

## Needs
- core-11.

## Pesquisa
[Pesquisa para o game design do Arraial](https://claude.ai/artifact/BYmJLKTPpQzccwKqDxxhyX) (2026-12-24): jogos parecidos, queixas dos jogadores, história do litoral no século XVI e uma proposta. As recomendações dela aparecem abaixo nos ⚠️, e só valem depois de confirmadas.

## Decisões do usuário
- ✅ **Gênero:** city builder com colony sim, em um Brasil colonial e com clima cozy (the user, 2026-12-24).
- ✅ **Escravidão e povos indígenas:** o jogo não trata desses assuntos. As etnias continuam presentes entre os moradores (the user, 2026-12-24).
- ✅ **Lugar:** a cidade nasce ao lado da praia onde as naus chegam, na foz de um rio. O mar tem ondas baixas que quebram com espuma branca (core-08 e core-14) (the user, 2026-12-24).
- ✅ **Começo:** barracas simples, o mais perto possível da história (the user, 2026-12-24).
- ✅ **Evolução:** a arquitetura muda à vista conforme o player avança, com a referência visual de Civilization (the user, 2026-12-24).
- ✅ **Recursos:** é preciso coletar para manter a cidade (fazendas, madeira, mineração e outros), e mais ainda com a chegada de navios e o nascimento de crianças (the user, 2026-12-24).

## Behavior
Ideias trazidas pelo usuário em 2026-12-23 e 2026-12-24:

**Loop**, com referência em Town to City:
1. Os primeiros navegantes chegam e vivem em barracas na praia.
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
- ⚠️ **Lugar real ou inventado?** Recomendação: inventado, inspirado no Brasil colonial.
- ⚠️ **Readaptação:** é livre e imediata, ou tem custo, espera ou incômodo para o morador?
- ⚠️ **Pontos negativos:** quais existem em um jogo cozy? Alguém pode ir embora? Existe como perder? Recomendação: não há derrota nem morte por fome; a falta freia o crescimento.
- ⚠️ **Progressão histórica:** quais Épocas existem, que período cobrem e o que muda em cada uma? Casas antigas evoluem sozinhas? Recomendação: quatro etapas (Desembarque, Arraial, Vila e Cidade), casa por casa, e o player pode manter uma casa antiga.
- ⚠️ **Economia:** além dos recursos, há dinheiro? Quais recursos e cadeias existem? Recomendação: trocas com as naus, sem moeda no começo, e cadeias de até três passos.
- ⚠️ **Moradores:** são indivíduos com nome e família ou uma população geral? Recomendação: famílias com nome.
- ⚠️ **Obra:** quanto tempo leva, o que acontece sem construtores livres e se mudar uma casa pronta também vira obra?
- ⚠️ **Fazendas:** como as adições são marcadas e o que cada uma produz?
- ⚠️ **Tempo:** o ciclo de dia e noite corre sozinho? Em que ritmo? Há estações? Recomendação: chuva e seca.
- ⚠️ **Clima:** o que muda o vento e traz uma tempestade? Ela tem chuva e raios? É só visual ou afeta a cidade e os moradores? Recomendação: avisa antes e pausa a pesca e as obras, sem destruir casas.
- ⚠️ **Controle sobre a casa:** o que o player escolhe à mão além de "outra versão"?
- ⚠️ **Outras câmeras:** só maquete, ou também um passeio na altura da rua?
- ⚠️ **Escultura do terreno:** entra no jogo, e com que limite?

## Acceptance criteria

**Verifiable**
- Nenhum ⚠️ em aberto; novos termos estão no `GLOSSARY.md`; as specs de jogo derivadas estão no `status.html`.

**Playtest**
- O usuário lê o documento e reconhece o jogo que quer fazer.
