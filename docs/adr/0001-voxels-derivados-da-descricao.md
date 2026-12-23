# Os voxels são derivados, a descrição é a verdade

O mundo guarda apenas descrições (contorno do lote, tipo, época, seed, parâmetros, traçado das ruas, relevo) e os voxels são sempre regenerados a partir delas. Assim o save fica pequeno, uma construção pode se readaptar quando a rua ou a época muda, e qualquer nível de detalhe pode ser refeito.

## Consequências

- O player nunca edita voxels individuais; toda ação dele altera uma descrição.
- A geração precisa ser determinística: a mesma descrição produz sempre os mesmos voxels.
- Mudar um gerador muda a aparência de cidades já salvas.
