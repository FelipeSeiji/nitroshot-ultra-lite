# NitroShot Ultra Lite em Rust

Linux x86-64 com KDE Plasma 6, Wayland e um monitor na origem 0,0.

## Instalação sem compilar

Baixe [o pacote para Linux x86-64](https://github.com/FelipeSeiji/nitroshot-ultra-lite/releases/download/v2.0.0/nitroshot-ultra-lite-2.0.0-linux-x86_64.tar.gz), extraia o arquivo e abra um terminal na pasta extraída. Execute `sh instalar.sh` sem sudo. O atalho Print precisa estar livre no KDE.

Print abre o seletor. Arraste com o botão esquerdo para copiar. Esc ou botão direito cancela. O menu permite salvar, copiar ou atrasar a captura. O PNG copiado usa arquivo temporário anônimo no diretório pessoal, com alternativa em memória se o sistema de arquivos não aceitar O_TMPFILE. O auxiliar termina quando a seleção da área de transferência muda.

## Compilação com Rust no_std e musl

Instale o alvo x86_64-unknown-linux-musl do Rust. Execute no diretório do projeto.

    cargo build --release --locked --target x86_64-unknown-linux-musl --bin nitroshot --bin nitroshot-painel
    CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo build --release --locked --target x86_64-unknown-linux-musl --bin nitroclip --bin nitroselect
    cp target/x86_64-unknown-linux-musl/release/nitroshot target/x86_64-unknown-linux-musl/release/nitroshot-painel target/x86_64-unknown-linux-musl/release/nitroclip target/x86_64-unknown-linux-musl/release/nitroselect .
    sh instalar.sh

A captura usa D-Bus de sessão unix:path e KWin ScreenShot2. O PNG é codificado em blocos com miniz_oxide. O painel Wayland xdg-shell de tamanho fixo usa panel.rle gerado de panel.svg. Cada sequência contém um contador u16 e uma cor ARGB u32 em little-endian. Esc fecha o painel. Setas e Enter selecionam as ações. O painel não oferece a integração do GTK com leitores de tela.

