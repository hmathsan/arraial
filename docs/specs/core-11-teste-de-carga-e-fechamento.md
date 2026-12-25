# core-11 — Teste de carga e fechamento do core

## Goal
Provar que o core aguenta uma cidade grande, fixar o tamanho do mapa e declarar o motor pronto para o game design.

## Needs
- core-01 a core-10 e core-12 a core-14.

## Behavior
- Uma cidade de teste de 256 × 256 m, com cerca de 200 casas, Ruas, água, vegetação e luzes, é gerada automaticamente.
- Ela é medida de perto, de longe, de dia, à noite e durante uma readaptação.
- O core está pronto quando o player consegue, em um mapa com colinas, vegetação, rio e praia:
  1. traçar uma Rua e pintar um Lote;
  2. ver nascer uma casa térrea caiada com Quintal, que se readapta se a Rua mudar;
  3. trocar a hora do dia, salvar e carregar, tudo dentro da meta de desempenho.

## Edge cases
- Se 256 m não couber na meta, o relatório mostra o que custa mais e qual é o maior tamanho que cabe.
- A RTX 5070 só serve de régua para a placa de vídeo. O processador fraco precisa de um limite próprio.

## Tuning knobs
- Tamanho do mapa; quantidade de casas da cidade de teste.

## Open defaults
- ✅ **Desenvolver em 128 m e testar carga em 256 m** (the user, 2026-12-23).
- ✅ **Placa mínima provisória:** classe GTX 1660, 1080p a 60 fps (the user, 2026-12-23).
- ⚠️ **Processador e memória mínimos:** classe Ryzen 5 3600 e 16 GB de RAM, também provisórios. Afetam a geração e a readaptação, que rodam no processador.

## Acceptance criteria

**Verifiable**
- Todos os testes das specs anteriores passam juntos, sem avisos.
- O relatório de medição da cidade de 256 m está no Result, com tempo de CPU e GPU, memória de vídeo, memória RAM e tempo de carga.
- A meta de quadro é atingida em 128 m. Para 256 m, o resultado é registrado e o tamanho final é decidido com o usuário.

**Playtest**
- O usuário constrói uma pequena vila do zero, salva, carrega e aprova o core.
