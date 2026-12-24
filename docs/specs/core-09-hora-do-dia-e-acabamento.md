# core-09 — Hora do dia e acabamento

## Goal
Chegar ao visual de maquete viva: luz semi-realista em qualquer hora, noite aconchegante e imagem final coesa.

## Needs
- core-03, core-06, core-08, core-13 e core-14.
- Prop de lampião, no formato definido na core-06.

## Behavior
- O player ajusta a hora do dia. Sol, céu, sombras e luz indireta acompanham.
- Ao entardecer, janelas e lampiões se acendem aos poucos, cada um em um momento. À noite, eles iluminam a rua e as paredes próximas.
- Uma névoa leve separa a cidade do fundo e reforça a escala de miniatura.
- O ajuste final de cor e exposição mantém as paredes caiadas claras sem estourar ao sol.
- Uma tela de configuração deixa o player escolher o nível de qualidade da luz (o padrão é o Ultra da core-03) e reduzir ou desligar o depth of field.

## Edge cases
- Passar o controle de hora rapidamente não deixa rastros nem piscadas na luz.
- Muitas luzes noturnas na tela: as mais distantes perdem a sombra antes de pesar no quadro.
- Fora do escopo: chuva, estações do ano e o ritmo do ciclo de dia e noite (game design).

## Tuning knobs
- Cor e intensidade do sol, do céu e da lua por hora.
- Horário e variação do acender das luzes; fração de janelas acesas; cor e alcance dos lampiões.
- Densidade da névoa; exposição; contraste; saturação.
- Valores de cada nível de qualidade.

## Open defaults
- ✅ **Hora ajustável desde o core, com luzes acesas à noite;** se o ciclo corre sozinho é decidido no game design (the user, 2026-12-23).
- ✅ **Estilo:** arte estilizada, luz semi-realista e depth of field forte (the user, 2026-12-23).

## Acceptance criteria

**Verifiable**
- Capturas fixas ao amanhecer, meio-dia, entardecer e noite são geradas pelo modo de medição.
- As quatro horas ficam na meta de quadro, pelo protocolo da core-01.
- Trocar o nível de qualidade não exige reiniciar o jogo.

**Playtest**
- As quatro capturas agradam, e a noite é aconchegante sem ficar escura demais para construir.
