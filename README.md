# OrbitBar

Barra flutuante para Windows desenvolvida em Rust como projeto de aprendizado.

## Como executar

Com Rust e Cargo instalados no Windows, execute `cargo run` na pasta do projeto. Com `visivel` definido como `true`, o programa abre uma janela sem bordas de até 1200 × 48 pixels, centralizada na parte inferior da área útil do monitor principal. Clique na barra ou pressione Esc com a janela em foco para fechar.

A mensagem de status ainda é fixa. A prévia preserva a barra de tarefas do Windows.

## Diário de desenvolvimento

- Aulas 1 a 6 — Mensagens de inicialização, variáveis, mutabilidade, dimensões, visibilidade e comparações em `src/main.rs`.
- Primeira janela — Criação da janela Win32, desenho com GDI, cantos arredondados e tratamento de eventos em `src/lib.rs`.

- Integração — O programa principal usa `visivel`, `largura` e `altura` para controlar a janela.

## Próxima etapa

Validar a largura antes de abrir a janela e tratar falhas de abertura sem interromper o programa.

Execute `cargo test` para verificar a centralização e o limite de largura.

## Licença

A OrbitBar está disponível gratuitamente para fins não comerciais sob a [PolyForm Noncommercial 1.0.0](LICENSE). Você pode estudar, modificar e compartilhar o código conforme os termos da licença. Ao redistribuir, inclua a licença ou o link indicado nela e mantenha os avisos obrigatórios.

Para usos comerciais fora das permissões da licença, solicite autorização prévia aos titulares dos direitos.

Required Notice: Copyright (c) 2026 OrbitBar contributors
