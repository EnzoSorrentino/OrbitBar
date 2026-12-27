# OrbitBar

Projeto de estudo em Rust com o objetivo de criar uma barra de tarefas personalizada para Windows.

Por enquanto, o programa roda no terminal. Ele exibe as etapas de inicialização, as dimensões e a visibilidade da barra. A interface gráfica ainda não foi implementada.

## Diário de aprendizado

- Aulas 1 e 2 — Exibir mensagens com `println!` e usar variáveis para o nome e a versão.
- Aula 3 — Alterar o status com `let mut`.
- Aula 4 — Representar dimensões com `i32` e visibilidade com `bool`.
- Aula 5 — Escolher uma mensagem com `if` e `else`.
- Aula 6 — Comparar a largura com o limite de 1920 pixels.

## Próximo exercício

Usar `else if` para identificar larguras menores que 600 pixels. Testar os valores 599, 600, 1920 e 1921.

## Como executar

Com Rust e Cargo instalados, execute `cargo run` na pasta que contém o arquivo `Cargo.toml`.
