# Specs do Arraial

O andamento fica em [status.html](status.html) (abra no navegador). Ele é a única fonte da verdade sobre progresso: quem altera uma spec atualiza a linha dela na mesma mudança.

- Os termos do projeto estão em [GLOSSARY.md](../../GLOSSARY.md). Este projeto **não** usa `CONTEXT.md`.
- As decisões técnicas estão em [docs/adr](../adr/).
- Documentos em português, código em inglês.
- ⚠️ é uma escolha ainda não confirmada: não se implementa uma spec com ⚠️ em aberto. ✅ é uma escolha confirmada, com autor e data.

## Ordem de construção

A ordem é a da tabela, não a do número: core-12, core-13 e core-14 foram criadas depois.

| Spec | Entrega | Depende de |
|---|---|---|
| [core-01](core-01-fundacao-e-camera.md) | Fundação, câmera de maquete e medição | nada |
| [core-02](core-02-voxels-malhas-e-lod.md) | Voxels de 10 cm, malhas e LOD | core-01 |
| [core-03](core-03-prototipo-medido-de-gi.md) | Protótipo medido de GI | core-02 |
| [core-04](core-04-terreno-malha-e-ruas.md) | Terreno, Malha e Ruas | core-02 |
| [core-05](core-05-lotes.md) | Lotes | core-04 |
| [core-06](core-06-casa-terrea-caiada.md) | Casa térrea caiada com Quintal | core-05 |
| [core-07](core-07-readaptacao.md) | Readaptação | core-06 |
| [core-12](core-12-prototipo-medido-de-movimento.md) | Protótipo medido de voxels em movimento | core-06 |
| [core-08](core-08-agua-e-costa.md) | Água: rio com correnteza e praia | core-04, core-06, core-12 |
| [core-14](core-14-mar-e-ondas.md) | Mar com ondas na praia | core-08, core-12 |
| [core-13](core-13-vegetacao.md) | Vegetação | core-06, core-08, core-12 |
| [core-09](core-09-hora-do-dia-e-acabamento.md) | Hora do dia e acabamento | core-03, core-06, core-08, core-13, core-14 |
| [core-10](core-10-salvar-e-carregar.md) | Salvar e carregar | core-07, core-08, core-13 |
| [core-11](core-11-teste-de-carga-e-fechamento.md) | Teste de carga e fechamento do core | core-01 a core-10 e core-12 a core-14 |
| [design-01](design-01-game-design.md) | Game design | core-11 |
