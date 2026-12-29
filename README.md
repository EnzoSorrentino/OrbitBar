# OrbitBar 0.5.0

Barra flutuante para a área de trabalho do Windows, escrita em Rust com Win32, Direct2D e DirectWrite. As cápsulas ficam centralizadas na parte inferior do monitor principal e se ocultam quando você usa outro aplicativo.

## Novidades da versão 0.5.0

As cápsulas aceitam reordenação por arraste e expansão opcional ao passar o mouse. O painel musical inclui seleção de player, visualizador da saída do Windows e letras LRC locais. O monitoramento combina CPU, RAM, GPU, rede, disco e limites do Codex. A Central de Controle reúne mixer por aplicativo, microfone, conexões e brilho em monitores compatíveis.

## Como começar

1. Baixe o [executável portátil para Windows x64](https://github.com/EnzoSorrentino/OrbitBar/releases/download/v0.5.0/OrbitBar-v0.5.0-windows-x64.exe) e coloque-o em uma pasta onde você possa salvar arquivos.
2. Na primeira abertura, escolha os módulos, a ordem, os aplicativos fixados e um dos cinco temas. Clique em **Salvar e abrir barra**.
3. Pressione **Win + D** para ver a área de trabalho. Clique com o botão direito na barra para configurar ou sair.

As preferências ficam em `orbitbar.ini` ao lado do executável portátil. Nas próximas execuções, a barra usa as escolhas salvas. Pressione **Esc** ou clique fora para recolher um painel.

## Módulos

- **Apps** — Iniciar, Pesquisa, Visão de Tarefas e até oito atalhos. Clique no separador para ver as abas Fixados e Abertos. Use o botão direito em uma linha para fixar ou desafixar.
- **Mídia** — Capa, faixa, artista, reprodução e busca quando o player permitir. O controle de volume afeta o sistema.
- **Notificações** — Lista por aplicativo, contagem e limpeza com confirmação. Requer identidade de pacote e autorização do Windows. A versão portátil oculta esse recurso. Consulte o [guia de preparação do MSIX](packaging/README.md).
- **Sistema** — Volume, saída de áudio, Wi-Fi, Bluetooth e bateria conforme os dispositivos disponíveis. Clique na saída para abrir os ajustes de som do Windows.
- **Uso** — CPU, RAM ou percentual da cota do Codex consumida. A opção Codex requer o CLI instalado e autenticado. A consulta ocorre a cada cinco minutos e dados indisponíveis ficam ocultos.
- **Relógio** — Hora, data, calendário em português e notificações do dia quando autorizadas.

## Compilar no Windows

Com Rust e Cargo instalados, execute na raiz do projeto

```powershell
cargo test --locked
cargo build --release --locked
```

O executável fica em `target/release/orbitbar.exe`. Consulte [NOTAS.md](NOTAS.md) para acompanhar as decisões e os testes da refatoração.

## Licença

A OrbitBar está disponível gratuitamente para fins não comerciais sob a [PolyForm Noncommercial 1.0.0](LICENSE). Você pode estudar, modificar e compartilhar o código conforme os termos da licença. Ao redistribuir, inclua a licença ou o link indicado nela e mantenha os avisos obrigatórios.

Para usos comerciais fora das permissões da licença, solicite autorização prévia aos titulares dos direitos.

Required Notice: Copyright (c) 2026 OrbitBar contributors
