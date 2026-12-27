# OrbitBar · Redesenho após a v0.3.0

## Decisões
- A referência é a faixa fina sobre o papel de parede azul. Alvo de 36 unidades independentes de DPI, intervalos de 6 e margem inferior de 8 na área útil do monitor principal.
- Manter Win32, UpdateLayeredWindow, leitura WinRT da mídia e amostras reais de uso. Trocar apenas o desenho das cápsulas e textos por Direct2D e DirectWrite.
- Sem dados simulados. A ordem completa será apps, mídia, notificações, sistema, uso e relógio. Ausências não reservam espaço.
- O indicador futuro usa os limites do Codex via account/rateLimits/read, se disponíveis, e não a janela de contexto.

## Etapas e pendências
1. Cápsulas com os recursos existentes. Aguardar aprovação visual.
2. Expansão na própria barra em 250 ms e painel musical. Exibir posição e busca apenas quando o player permitir. Volume do sistema por padrão.
3. Configuração em português na primeira abertura, ordem, visibilidade, apps e persistência em orbitbar.ini.
4. Iniciar, Pesquisa, Visão de Tarefas, janelas abertas, fixação e painel de apps.
5. Sistema, notificações, CPU/RAM/Codex e calendário. Verificar permissão e identidade de pacote para notificações. Sem acesso, ocultar lista e contadores. Ocultar hardware ausente.
