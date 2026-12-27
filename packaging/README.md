# OrbitBar com identidade MSIX

O programa avulso continua portátil. Para o Windows oferecer a permissão de leitura de notificações, este manifesto opcional declara a capacidade [userNotificationListener](https://learn.microsoft.com/en-us/windows/uwp/controls-and-patterns/tiles-and-notifications/notification-listener). O pacote usa runFullTrust para iniciar o executável Win32. O acesso ainda depende de autorização do usuário e do suporte da instalação do Windows.

No Windows x64, abra o PowerShell na raiz do projeto. Compile com Rust e prepare os arquivos para inspeção.

```powershell
cargo build --release
.\packaging\msix.ps1 -ApenasPreparar
```

Para gerar o pacote, use o terminal do Windows SDK com MakeAppx.exe disponível no PATH. Também é possível informar o caminho completo com o parâmetro -MakeAppx.

```powershell
.\packaging\msix.ps1 -Publicador 'CN=OrbitBar'
```

Substitua o publicador pelo Subject exato do certificado de assinatura. O script gera uma pasta nova sob target a cada execução e mostra o caminho do arquivo ao terminar. A versão e a arquitetura ficam no AppxManifest.xml. O script não assina, instala ou publica o pacote. Para instalar, será preciso [assinar o pacote com um certificado confiável](https://learn.microsoft.com/en-us/windows/msix/package/sign-app-package-using-signtool).

Na versão empacotada o INI fica na pasta LocalState do aplicativo. A versão portátil mantém o INI junto do executável. Nenhum INI entra no pacote.

Depois da instalação, abra a OrbitBar pelo menu Iniciar. Solicite o acesso pelo menu de contexto da barra. Quando permitido, a barra consulta os avisos ativos da Central de Notificações a cada quatro segundos e os mantém em memória. O calendário considera apenas os avisos de hoje ainda disponíveis. Limpar remove da Central os avisos listados após confirmação.
