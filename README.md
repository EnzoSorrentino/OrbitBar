# OrbitBar 0.3.0

Barra flutuante para Windows criada em Rust com Win32 e GDI. Os três blocos ficam acima das janelas, na parte inferior da área útil do monitor principal. A barra de tarefas do Windows permanece disponível.

## Controles

- Esquerda — Explorador de Arquivos, Bloco de Notas, Calculadora e Configurações.
- Centro — Faixa anterior, reproduzir ou pausar, próxima faixa, diminuir e aumentar o volume. A barra acompanha a sessão de mídia do Windows e mostra título, artista, capa e estado de reprodução quando o aplicativo fornece esses dados.
- Direita — Uso de CPU e RAM do sistema, dia da semana, data e horário local com segundos. Clique no X para fechar ou pressione Esc com a barra em foco.

## Aparência

Os painéis usam vidro translúcido com cantos de 12 px. O desfoque depende do suporte do Windows ao material acrílico. Passe o mouse sobre os botões para realçá-los.

Clique no símbolo à esquerda para alternar entre quatro paletas. Para personalizar a primeira, copie o arquivo [orbitbar.ini](orbitbar.ini) para a pasta do executável, edite as cores no formato `#RRGGBB` e pressione F5 com a barra em foco.

## Executar no Windows

Com Rust e Cargo instalados, abra o terminal na pasta do projeto e execute `cargo run --release`. Para compilar sem abrir, use `cargo build --release`. O arquivo gerado fica em `target/release/orbitbar.exe`.

## Guia do código

- `src/main.rs` configura largura, altura e visibilidade.
- `src/lib.rs` posiciona a janela e recebe eventos do Windows.
- `src/interface.rs` desenha os blocos, textos e ícones.
- `src/acoes.rs` identifica o botão sob o cursor e executa a ação.
- `src/relogio.rs` formata a hora e a data.

- `src/midia.rs` consulta a sessão ativa em segundo plano e redimensiona a capa.
- `src/uso.rs` calcula os percentuais de CPU e RAM.
- `src/icones.rs` carrega os ícones nativos dos atalhos.
- `src/tema.rs`, `src/animacao.rs` e `src/vidro.rs` controlam cores, transições e acrílico.

Execute `cargo test --release` para verificar posicionamento, relógio, áreas de clique, cores, animação, composição do vidro, cantos, cálculo de CPU e leitura da capa.

## Licença

A OrbitBar está disponível gratuitamente para fins não comerciais sob a [PolyForm Noncommercial 1.0.0](LICENSE). Você pode estudar, modificar e compartilhar o código conforme os termos da licença. Ao redistribuir, inclua a licença ou o link indicado nela e mantenha os avisos obrigatórios.

Para usos comerciais fora das permissões da licença, solicite autorização prévia aos titulares dos direitos.

Required Notice: Copyright (c) 2026 OrbitBar contributors
