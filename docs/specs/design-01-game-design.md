# design-01 — Game design

> Rascunho com as ideias já levantadas. Será detalhado com o usuário depois do core (core-11). Nada aqui autoriza implementação.

## Goal
Definir o que o player faz, por que continua jogando e como a cidade evolui, em um jogo cozy que não seja isento de pontos negativos.

## Needs
- core-11.

## Pesquisa
[Pesquisa para o game design do Arraial](https://claude.ai/artifact/BYmJLKTPpQzccwKqDxxhyX) (2026-12-24): jogos parecidos, queixas dos jogadores, história do litoral no século XVI e uma proposta. O usuário leu e concordou com as recomendações em 2026-12-25; as que ainda não foram confirmadas aparecem abaixo nos ⚠️.

## Decisões do usuário
- ✅ **Gênero:** city builder com colony sim, em um Brasil colonial e com clima cozy (the user, 2026-12-24).
- ✅ **Escravidão e povos indígenas:** o jogo não trata desses assuntos. As etnias continuam presentes entre os moradores (the user, 2026-12-24).
- ✅ **Lugar:** a cidade nasce ao lado da praia onde as naus chegam, na foz de um rio. O mar tem ondas baixas que quebram com espuma branca (core-08 e core-14) (the user, 2026-12-24).
- ✅ **Começo:** barracas simples, o mais perto possível da história (the user, 2026-12-24).
- ✅ **Evolução:** a arquitetura muda à vista conforme o player avança, casa por casa. De Civilization vem só a ideia de reconhecer a Época pelo visual (the user, 2026-12-25).
- ✅ **Recursos:** é preciso coletar para manter a cidade (fazendas, madeira, mineração e outros), e mais ainda com a chegada de navios e o nascimento de crianças (the user, 2026-12-24).
- ✅ **Lugar inventado,** inspirado no Brasil colonial, sem cidades, datas ou nomes reais, nem frases como "terra vazia" e "descobrimento" (the user, 2026-12-25).
- ✅ **Quatro Épocas:** Desembarque, Arraial, Vila e Cidade (the user, 2026-12-25).
- ✅ **Sem dinheiro:** a economia é de trocas com as Naus (the user, 2026-12-25).
- ✅ **Sem derrota no modo normal,** e um nível de dificuldade maior em que dá para perder, para quem já joga o gênero (the user, 2026-12-25).
- ✅ **Famílias com nome,** com nomes e sobrenomes brasileiros gerados (the user, 2026-12-25).
- ✅ **Duas estações,** chuva e seca, que tornam o estoque importante (the user, 2026-12-25).
- ✅ **Tempestades** fazem parte do jogo, com aviso antes e sem destruir casas (the user, 2026-12-25).
- ✅ **Sabor da terra:** destaque para raízes, frutas e comidas típicas brasileiras (the user, 2026-12-25).
- ✅ **Tintas:** urucum (laranja), anil (azul) e uma árvore inventada de madeira vermelha. O pau-brasil fica fora (the user, 2026-12-25).

## Behavior
**Loop:**
1. Uma Nau aparece no horizonte com Famílias, ferramentas e um pedido.
2. O player prepara camas, comida e o que foi pedido.
3. As Famílias desembarcam, escolhem ofícios e começam a produzir.
4. Com mais gente e materiais, as casas são reformadas uma a uma, e a cidade alcança um marco.
5. A Nau parte com a troca e volta com algo novo. Entre uma e outra, crianças nascem.

**Regras contra as queixas do gênero:**
- Toda Nau traz um objetivo, e a última Época tem um projeto grande: a igreja matriz, com uma arquitetura muito acima do resto da cidade.
- Ninguém morre de fome no modo normal. A falta avisa antes e freia o crescimento.
- Uma cadeia tem no máximo três passos, e um clique mostra por que algo está parado.
- O Desembarque é o tutorial, com uma lição por vez.
- O número de moradores visíveis tem um limite, medido desde o começo.

**Épocas:**

| Época | O que se vê | O que libera a próxima | O que a Nau leva (exemplos) |
|---|---|---|---|
| Desembarque | Nau ancorada, barracas de vela, ranchos de palha, fogueira | Água, lenha, pesca e um abrigo por Família | Água, peixe, lenha |
| Arraial | Pau a pique com teto de palha, roças, capela de palha, cerca | Olaria, madeira serrada e as primeiras crianças | Farinha, peixe seco, madeira |
| Vila | Paredes caiadas e telha de barro, praça, mercado, cais | Pedra, cal e ofícios variados | Tábuas, açúcar, tecido |
| Cidade | Sobrados, pedra e cal, azulejos, igreja matriz, ruas calçadas | Projetos grandes e pedidos sem fim | Tecidos finos e outros produtos refinados |

**Evolução das casas:** quando há material e um trabalhador livre, ele reforma uma casa para a Época atual, e isso gasta recursos. As casas mudam uma de cada vez, e casas de Épocas diferentes convivem. A casa nunca volta de Época, e o player pode manter uma casa antiga.

**Recursos:**

| Necessidade | De onde vem | Vira |
|---|---|---|
| Comida | Pesca, mandioca e outras raízes, horta, feijão, pomar, criação | Farinha, peixe seco, carne-seca |
| Construção | Madeira, palha, barro, pedra, conchas | Tábua, telha, cal |
| Conforto | Água, lenha, algodão, plantas de tinta | Refeição quente, tecido, tecido tingido |
| Troca com as Naus | Sal, cana, excedentes | Açúcar; as Naus trazem sementes, ferramentas e azulejos |

As frutas da terra são goiaba, pitanga, maracujá, abacaxi e jabuticaba. Coco, manga e jaca chegam como sementes nas Naus. O ouro fica fora: é do interior.

**Tinta** é um só recurso, venha do urucum, do anil ou da árvore vermelha. A origem muda apenas a cor do tecido, das roupas e dos toldos, e nunca o valor ou a receita. O tecido tingido serve de conforto e de troca com as Naus.

**Moradores:** cada Família tem sobrenome, casa e ofícios. Os nomes saem de listas de nomes e sobrenomes brasileiros, com regras simples: o filho costuma herdar o sobrenome do pai, às vezes o da mãe ou os dois, e muitas vezes repete o nome de um parente. As crianças crescem e escolhem o próprio ofício.

**Estações:** na chuva a roça rende; na seca ela rende menos, e a cidade vive do estoque. O efeito nas obras e nos materiais se define na spec das estações.

O ponto de chegada na praia tem o papel da estação de trem de Town to City.

**Propriedades que crescem por adições**, com referência em Manor Lords: uma fazenda começa pela sede, ganha áreas de plantio e depois armazéns, sempre ligados a ela.

**Clima** (ideia de 2026-12-24): ventos variados e tempestades. O core já entrega o vento em quatro forças, da calmaria à tempestade (core-12).

**Obra** (ideia de 2026-12-24): o player marca o espaço e, em vez da casa pronta, aparece no chão uma zona de construção, com madeiras de apoio e um esqueleto provisório. Quando houver NPCs, os construtores chegam e erguem a casa, e dá para vê-la subir de baixo para cima até ficar pronta. O core já monta a casa de baixo para cima, comandada por um progresso de 0 a 100% (core-07); falta o resto.

**Tipos de Construção previstos:** acampamento, fazenda e sobrado, depois da casa térrea.

## Edge cases
- A definir com o loop.

## Tuning knobs
- A definir com o loop.

## Open defaults
- ⚠️ **Nome da árvore de tinta vermelha:** recomendação: "rubreira", formado como laranjeira. O nome não pode lembrar o pau-brasil nem usar palavra indígena.
- ⚠️ **Pratos típicos:** recomendação: a refeição quente é um só recurso, e o prato que aparece depende dos ingredientes que a cidade tem (peixe com pirão, moqueca, caldo de mandioca, feijão com farinha e, na Cidade, feijoada). Um prato novo rende um pequeno agrado, e nunca uma cadeia nova.
- ⚠️ **Readaptação:** é livre e imediata, ou tem custo, espera ou incômodo para o morador?
- ⚠️ **Modo difícil:** o que faz perder? Recomendação: as Famílias vão embora quando a falta dura muito, e o jogo acaba se todas partirem, sem mortes na tela.
- ⚠️ **Obra:** quanto tempo leva, o que acontece sem construtores livres e se mudar uma casa pronta também vira obra?
- ⚠️ **Fazendas:** como as adições são marcadas e o que cada uma produz?
- ⚠️ **Tempo:** o ciclo de dia e noite corre sozinho? Em que ritmo? Quanto dura cada estação?
- ⚠️ **Clima:** o que muda o vento e traz uma tempestade? Ela tem chuva e raios? Recomendação: mais comum na estação da chuva, e pausa a pesca e as obras.
- ⚠️ **Controle sobre a casa:** o que o player escolhe à mão além de "outra versão"?
- ⚠️ **Outras câmeras:** só maquete, ou também um passeio na altura da rua?
- ⚠️ **Escultura do terreno:** entra no jogo, e com que limite?

## Acceptance criteria

**Verifiable**
- Nenhum ⚠️ em aberto; novos termos estão no `GLOSSARY.md`; as specs de jogo derivadas estão no `status.html`.

**Playtest**
- O usuário lê o documento e reconhece o jogo que quer fazer.
