fn main() {
    let nome = "OrbitBar";
    let versao = "v0.0.1";
    let mut status = "Carregando componentes...";

    println!("{nome} {versao} iniciando!");
    println!("Status: {status}");

    status = "Inicializando interface...";
    println!("Status: {status}");

    status = "Online!";// Agora é sua vez!
    println!("Status: {status}");

    let largura: i32 = 1200;
    let altura: i32 = 48;
    let visivel: bool = true;

    println!("Largura: {largura}\nAltura: {altura}\nVisivel: {visivel}"); 

    if visivel {
        orbitbar::abrir(largura, altura).unwrap();
        println!("OrbitBar está visível!"); 
    } else {
        println!("OrbitBar está oculta!");
    }

    if largura > 1920 {
    println!("Barra muito grande!");
    } else {
    println!("Tamanho Aceito!");
    }
}
