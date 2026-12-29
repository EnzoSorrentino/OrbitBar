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

## Etapa 1 · entregue para confirmação visual
- A janela Win32 compõe Direct2D e DirectWrite sobre BGRA com alfa. Sem ativar vidro.rs, sem contorno, preenchimento preto a 96%, 36 DIPs de altura. Ícones nativos em cache. A barra de tarefas original continua intacta.
- Layout compartilhado pelo desenho e pelos cliques. Quatro atalhos atuais, mídia se houver título, volume, uso e relógio. Sem notificação fictícia. Em pausa, uma faixa com título continua acessível e as barras param. O equalizador representa reprodução, não frequências medidas.
- Temporário até os painéis: clique na mídia alterna reprodução, menu oferece faixas, −/alto-falante/+ controlam o sistema, clique no uso alterna CPU/RAM. Botão direito abre Configurar (paletas e indicador) ou Fechar OrbitBar. F5 recarrega o INI. A janela completa e a persistência das escolhas do menu entram na etapa 3.
- Testes: cargo fmt --check, cargo build, cargo test (9 aprovados), cargo build --release. O teste de composição verificou no Direct2D transparência, suavização e lacunas com e sem mídia, a 100%, 125% e 150%, sem mudar a escala do monitor.
- Verificação visual na máquina: capa e faixa reais, clique CPU/RAM, menu e saída. Corrigidos o símbolo de CPU ausente e a largura do texto musical. Falta aprovação do usuário. Sem etapa 2 iniciada.

## Etapa 2 · painel de música
- Clique na faixa para expandir a cápsula na mesma janela. Transição reversível de 250 ms, conteúdo com fade, base fixa. A faixa inferior fica livre para repetir o clique sem alterar o volume. Também recolhe com Esc, ao clicar em outra cápsula ou ao perder a ativação.
- A sessão WinRT fornece metadados, capa de 192 px e controles compatíveis. O trilho de tempo depende de posição e duração válidas. A busca só fica ativa quando permitida, com prévia no arraste e envio ao soltar. Sem sessão com título, a cápsula some.
- O controle de volume usa a saída multimídia padrão do Windows via Core Audio. Menos e mais ajustam dois pontos percentuais. O controle afeta todo o sistema. Não há associação presumida entre sessão de mídia e processo de áudio.
- Validação em Windows: cargo fmt --check, cargo build, cargo test (16 aprovados) e cargo build --release. Testados com sessão ativa o desenho, avanço do tempo, Esc, segundo clique e clique externo no relógio. A busca, a troca de faixa e o volume não foram acionados no player real para não interferir na reprodução.
- Para revisar, inicie uma faixa, clique no título e teste o recolhimento. Verifique em um player compatível os controles de reprodução, busca e volume. Aguardar aprovação visual antes da etapa 3.
Etapa 2 aprovada visualmente pelo usuário. Início da etapa 3 autorizado.

## Etapa 3 · Configurações
- Janela Win32 com Direct2D e DirectWrite antes da primeira barra e pelo menu Configurar. Salvar grava orbitbar.ini ao lado do executável e aplica as escolhas. Cancelar descarta o rascunho.
- Seis módulos reordenáveis, cinco temas, até oito executáveis fixados e seleção de CPU, RAM ou Codex. Se nada puder aparecer, a engrenagem permite reabrir as preferências. Notificações e limites do Codex dependem de fontes confiáveis na etapa 5.
- cargo fmt --check, cargo build, cargo test (20 aprovados) e cargo build --release. Confirmada abertura da janela na primeira execução. Pendente validar visualmente as escolhas, salvar, reabrir pelo menu e reiniciar antes da etapa 4.

## Etapa 4 · Aplicativos e área de trabalho
- Etapa 3 aprovada visualmente. A barra perde o modo sempre visível, acompanha a janela em primeiro plano e permanece abaixo dos aplicativos. Win+D ou foco no desktop permite acessá-la.
- Iniciar, Pesquisa e Visão de Tarefas acionam os atalhos do Windows. O separador ou espaço livre abre o painel. Fixados e Abertos têm páginas de quatro linhas. O botão direito em uma linha permite fixar ou desafixar e grava o INI.
- A identificação depende do caminho do processo. Janelas sem executável identificável podem ser ativadas, mas não fixadas. O Windows pode negar foco. O limite permanece em oito atalhos.
- cargo fmt --check, cargo build, cargo test (26 aprovados), cargo build --release. Processo iniciado com as preferências existentes. Pendente conferência visual com Win+D, alternância de foco, atalhos, restauração e menu de fixação. Aguardar aprovação antes da etapa 5.

## Etapa 5 · Sistema, Uso, Relógio e Notificações
- Etapa 4 aprovada visualmente. Sistema mostra os dispositivos identificados pelo Windows, volume geral e mudo. Clique na saída para trocá-la nas configurações do Windows. Relógio abre calendário mensal em português com navegação e avisos disponíveis de hoje.
- Uso detalha CPU ou RAM. Ao selecionar Codex, consulta account/rateLimits/read pelo Codex CLI a cada cinco minutos. Exibe o percentual consumido e omite respostas ausentes ou expiradas. Testado com respostas simuladas, sem consultar a conta do usuário. https://developers.openai.com/codex/app-server/
- Notificações, contador e limpeza dependem do UserNotificationListener, capacidade no manifesto e consentimento. A edição portátil oculta dados sem acesso. Consulte packaging/README.md. Configuração do MSIX fica no LocalFolder. Manifesto e ícones preparados, sem MakeAppx.exe para empacotar e testar o acesso real. https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener
- cargo fmt --check, cargo build, cargo test (34 aprovados) e cargo build --release. Testes Direct2D em 100%, 125% e 150%. Executável portátil iniciado. Pendentes a avaliação visual e o teste dos controles físicos. Nenhum push até aprovação visual do usuário.

## Publicação v0.4.0
- Etapa 5 aprovada visualmente. Publicação autorizada com o histórico integral das cinco etapas.
- Versão portátil Windows x64. Formatação, compilação de desenvolvimento, 34 testes e compilação otimizada aprovados na versão 0.4.0. MSIX opcional ainda sem validação de instalação.

## v0.5.0-alpha.1 · Dynamic Island 2.0
- Prévia local da primeira etapa. A mola amortecida leva 300 ms. A troca interpola o painel anterior e o próximo na mesma janela. Módulos que entram e saem animam a posição das demais cápsulas.
- Com a barra recolhida, arraste uma cápsula além do centro de outra e solte na marca. O INI preserva a ordem. Configurar → Expandir ao passar o mouse é opcional e começa desligado. A prévia abre após cerca de 420 ms e não dispara sobre os atalhos individuais.
- A capa fornece o tom de destaque da música. Sem capa, vale o tema. Volume, mudo e brilho usam dados reais com aviso de 1,5 s no desktop, sem painel aberto. Brilho depende de DDC/CI no monitor principal.
- cargo fmt --check, cargo build --locked, cargo test --locked (44 aprovados) e cargo build --release --locked, em modo offline. Teste de troca em 100%, 125% e 150%. Encerradas cinco cópias antigas de teste e iniciada uma prévia local com o INI existente. Pendente validação visual das interações e dos avisos no hardware do usuário. Aguardar aprovação antes da próxima etapa.

## v0.5.0-alpha.2 · Spotify e outros players
- Dynamic Island 2.0 aprovada visualmente. Prévia portátil da etapa 2 em pasta separada com Mídia ativada na cópia do INI. A seleção usa sessões WinRT, sem credenciais do Spotify. Com mais de uma sessão, clique no nome do player para escolher a origem ou voltar a Automático. Aleatório, repetição e busca dependem dos controles expostos.
- Gradiente radial e transição de faixa de 300 ms. O visualizador mede em memória o áudio da saída padrão via WASAPI, inclusive sons de outros apps, sem microfone, arquivos de áudio ou envio externo. A análise para ao pausar ou ocultar a barra.
- Para o botão Letra, forneça um arquivo UTF-8 de até 512 KiB em letras/Artista - Título.lrc ao lado do executável. Sem artista, use letras/Título.lrc. Substitua caracteres proibidos pelo Windows por _. A sincronização depende de posição válida. Não há download automático.
- cargo fmt --check, cargo build --offline --locked, cargo test --offline --locked (56 aprovados) e cargo build --release --offline --locked. Direct2D validado em 100%, 125% e 150%. Processo iniciado. Teste visual com players reais, áudio e letras locais pendente. Aguardar aprovação antes da etapa 3.

## v0.5.0-alpha.3 · Monitoramento avançado
- Etapa de mídia aprovada visualmente. O módulo Uso aceita uma seleção ordenada de CPU, RAM, Codex, GPU, Rede e Disco. O campo indicadores do INI guarda a ordem e uso preserva o primeiro item para compatibilidade. Clique em um indicador ou em uma aba para ver os detalhes.
- Gráficos dos últimos 60 s em memória. CPU por tempo ocupado, frequência média reportada pelo Windows, memória física e carga do motor mais ocupado da GPU com maior VRAM dedicada. VRAM e temperatura dependem do driver. Rede considera entrada e saída nas interfaces físicas, inclusive tráfego local. Disco acompanha a unidade do Windows. A barra compacta mostra entrada e leitura, o painel mostra os dois sentidos em cores diferentes.
- Para Codex, os intervalos de consulta são de cinco minutos. Ao selecionar Codex com Uso ativo, o histórico local de 24 h é atualizado em %LOCALAPPDATA%\OrbitBar\codex-24h.csv com instante e percentual, sem identificadores de conta. O arquivo é compartilhado pelas sessões deste usuário no PC. Para apagá-lo, desative o indicador, encerre a barra e remova o CSV. A conta real não foi consultada na validação.
- cargo fmt --check, cargo build --offline --locked, cargo test --offline --locked -- --include-ignored e cargo build --release --offline --locked passaram. Os 68 testes incluem os diagnósticos reais de CPU, RAM, RTX 3050, rede e disco e renderização em três escalas. Prévia em pasta separada com os cinco indicadores locais ativados. Aguardar confirmação visual antes da próxima etapa.

## v0.5.0-alpha.4 · Central de controle
- Etapa 3 aprovada. A cápsula Sistema inclui mixer por aplicativo, microfone, saídas, Wi-Fi, Bluetooth, energia e Não Perturbe. Volume por aplicativo muda em passos de cinco pontos. As listas dependem das permissões e dos dispositivos identificados pelo Windows.
- Troca da saída padrão, gerenciamento de conexões, energia e Não Perturbe abrem as respectivas configurações do Windows. O monitor compatível com DDC/CI oferece controle direto de brilho.
- Formatação, compilação, 73 testes e build de produção concluídos. Ajustes físicos de escrita e interação visual aguardam avaliação do usuário.

## Publicação v0.5.0
- Quatro etapas aprovadas visualmente. Compilações de desenvolvimento e produção, formatação e 73 testes concluídos no Windows x64.
