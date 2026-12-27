# OrbitBar 0.2.0

Barra flutuante para Windows criada em Rust com Win32 e GDI. Os três blocos ficam acima das janelas, na parte inferior da área útil do monitor principal. A barra de tarefas do Windows permanece disponível.

## Controles

- Esquerda — Explorador de Arquivos, Bloco de Notas, Calculadora e Configurações.
- Centro — Faixa anterior, reproduzir ou pausar, próxima faixa, diminuir e aumentar o volume. Os comandos de mídia dependem do aplicativo ativo. O símbolo de reprodução é fixo.
- Direita — Dia da semana, data e horário local com segundos. Clique no X para fechar ou pressione Esc com a barra em foco.

## Executar no Windows

Com Rust e Cargo instalados, abra o terminal na pasta do projeto e execute `cargo run --release`. Para compilar sem abrir, use `cargo build --release`. O arquivo gerado fica em `target/release/orbitbar.exe`.

## Guia do código

- `src/main.rs` configura largura, altura e visibilidade.
- `src/lib.rs` posiciona a janela e recebe eventos do Windows.
- `src/interface.rs` desenha os blocos, textos e ícones.
- `src/acoes.rs` identifica o botão sob o cursor e executa a ação.
- `src/relogio.rs` formata a hora e a data.

Execute `cargo test --release` para verificar o posicionamento, a formatação e as áreas de clique.

## Licença

A OrbitBar está disponível gratuitamente para fins não comerciais sob a [PolyForm Noncommercial 1.0.0](LICENSE). Você pode estudar, modificar e compartilhar o código conforme os termos da licença. Ao redistribuir, inclua a licença ou o link indicado nela e mantenha os avisos obrigatórios.

Para usos comerciais fora das permissões da licença, solicite autorização prévia aos titulares dos direitos.

Required Notice: Copyright (c) 2026 OrbitBar contributors
