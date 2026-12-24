# core-10 — Salvar e carregar

## Goal
Guardar a cidade em um arquivo pequeno e trazê-la de volta igual.

## Needs
- core-07, core-08 e core-13.
- ADR [0001](../adr/0001-voxels-derivados-da-descricao.md).

## Behavior
- O player salva, carrega e começa uma cidade nova.
- O arquivo guarda só descrições: seed do mapa, Malha já relaxada, Ruas, Lotes e parâmetros das Construções, hora do dia e câmera. Nenhum voxel é salvo. O estado da água e do vento também não: ao carregar, eles recomeçam já em movimento.
- Ao carregar, a cidade é gerada de novo, começando pelo que a câmera vê.

## Edge cases
- Queda no meio do salvamento não pode estragar o save anterior.
- Arquivo corrompido ou de versão mais nova: mensagem clara, sem fechar o jogo e sem apagar o arquivo.
- Todo arquivo leva o número da versão do formato.

## Tuning knobs
- Intervalo e quantidade de salvamentos automáticos.

## Open defaults
- ✅ **O save guarda descrições, nunca voxels** (the user, 2026-12-23).
- ⚠️ **Geradores que mudam:** durante o desenvolvimento, uma cidade salva pode mudar de aparência quando um gerador é alterado. Antes do lançamento, decidimos se cada casa guarda a versão do gerador que a criou.
- ⚠️ **Salvamento automático:** ligado, a cada 5 minutos, mantendo os 3 últimos.

## Acceptance criteria

**Verifiable**
- Teste: salvar e carregar devolve a mesma descrição e o mesmo hash de voxels.
- Teste: arquivo cortado, vazio ou de versão desconhecida gera erro tratado e segue intacto.
- O tamanho do arquivo e o tempo de carga da cena de 50 casas ficam no Result.

**Playtest**
- Carregar uma cidade é rápido e ela volta exatamente como estava.
