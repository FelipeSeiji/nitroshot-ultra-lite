# NitroShot Ultra Lite em Rust

As instruções de compilação abaixo valem para a branch principal. Os pacotes de versões anteriores podem conter auxiliares antigos.

## Renderização adaptativa em v2.0.3

O painel ajusta os lotes de escrita entre uma, duas e quatro linhas e informa ao compositor as regiões alteradas nos indicadores de foco e opções.

## Editor de capturas nativo

O editor e o gravador são executáveis Rust separados. Para compilar ambos no Debian, instale pkg-config, libglib2.0-dev e libgstreamer1.0-dev. Execute antes de instalar o painel.

```sh
cargo build --locked --release --manifest-path extras/Cargo.toml
cp extras/target/release/nitroshot-edit extras/target/release/nitroshot-record .
```

O editor requer X11 ou XWayland de 24 bits. Use o mouse para marcar um retângulo, uma seta, uma cobertura ou um recorte. Z desfaz e S salva uma cópia numerada. O editor usa armazenamento temporário de quatro bytes por pixel e lê a imagem por linhas. Limites de 16.384 pixels de largura, 65.535 de altura, 100 milhões de pixels e 1.024 marcações. A gravação de vídeo continua separada do editor.


## Janela principal

No painel principal, pressione E para editar uma captura PNG ou G para iniciar o gravador experimental. Os atalhos chamam nitroshot-edit e nitroshot-record em ~/.local/bin. Esses processos substituem o painel e consomem memória adicional. O gravador precisa da autorização de compartilhamento pelo portal do ambiente gráfico.

Os executáveis desta versão incluem os atalhos descritos acima.


Linux x86-64 com KDE Plasma 6, Wayland e um monitor na origem 0,0.

## Instalação sem compilar

Baixe [o pacote para Linux x86-64](https://github.com/FelipeSeiji/nitroshot-ultra-lite/releases/download/v2.0.3/nitroshot-ultra-lite-2.0.3-linux-x86_64.tar.gz), extraia o arquivo e abra um terminal na pasta extraída. Execute `sh instalar.sh` sem sudo. O atalho Print precisa estar livre no KDE.

Print abre o seletor. Arraste com o botão esquerdo para copiar. Esc ou botão direito cancela. O menu permite salvar, copiar ou atrasar a captura. O PNG copiado usa arquivo temporário anônimo no diretório pessoal, com alternativa em memória se o sistema de arquivos não aceitar O_TMPFILE. O auxiliar termina quando a seleção da área de transferência muda.

## Compilação com Rust no_std e musl

Instale o alvo x86_64-unknown-linux-musl do Rust. Execute no diretório do projeto.

    cargo build --release --locked --target x86_64-unknown-linux-musl --bin nitroshot --bin nitroshot-painel
    CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo build --release --locked --target x86_64-unknown-linux-musl --bin nitroclip --bin nitroselect
    cp target/x86_64-unknown-linux-musl/release/nitroshot target/x86_64-unknown-linux-musl/release/nitroshot-painel target/x86_64-unknown-linux-musl/release/nitroclip target/x86_64-unknown-linux-musl/release/nitroselect .
    sh instalar.sh

A captura usa D-Bus de sessão unix:path e KWin ScreenShot2. O PNG é codificado em blocos com miniz_oxide. O painel Wayland xdg-shell de tamanho fixo usa `panel.rle`. Esc fecha o painel. Setas e Enter selecionam as ações. O painel não oferece a integração do GTK com leitores de tela.

## Gravação e edição

Abra `nitroshot-edit imagem.png` ou use KDialog para escolher a imagem. O gravador experimental requer KDialog, GStreamer, gstreamer1.0-pipewire, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good e o portal ScreenCast. Execute `nitroshot-record`, escolha uma janela ou tela e clique em Parar e salvar. O vídeo WebM VP8 sem áudio fica na subpasta NitroShot de Vídeos. Para testar apenas a codificação, use `nitroshot-record --test amostra.webm`.
