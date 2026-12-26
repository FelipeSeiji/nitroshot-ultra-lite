# NitroShot Ultra Lite em Rust

KDE Plasma 6 com Wayland, Linux x86-64, testado no Debian 13 com um monitor na origem 0,0. Compile antes de executar o instalador. O atalho Print precisa estar livre no KDE.

Print abre o seletor. Arraste com o botão esquerdo para copiar. Esc ou botão direito cancela. O menu permite salvar, copiar ou atrasar a captura. O PNG copiado usa arquivo temporário anônimo no diretório pessoal, com alternativa em memória se o sistema de arquivos não aceitar O_TMPFILE. O auxiliar termina quando a seleção da área de transferência muda.

## Compilação com Rust no_std e musl

Instale o alvo x86_64-unknown-linux-musl do Rust. Execute no diretório do projeto.

    cargo build --release --locked --target x86_64-unknown-linux-musl --bin nitroshot --bin nitroshot-painel
    CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo build --release --locked --target x86_64-unknown-linux-musl --bin nitroclip --bin nitroselect
    cp target/x86_64-unknown-linux-musl/release/nitroshot target/x86_64-unknown-linux-musl/release/nitroshot-painel target/x86_64-unknown-linux-musl/release/nitroclip target/x86_64-unknown-linux-musl/release/nitroselect .
    sh instalar.sh

A captura usa D-Bus de sessão unix:path e KWin ScreenShot2. O PNG é codificado em blocos com miniz_oxide. O painel Wayland xdg-shell de tamanho fixo usa panel.rle gerado de panel.svg. Cada sequência contém um contador u16 e uma cor ARGB u32 em little-endian. Esc fecha o painel. Setas e Enter selecionam as ações. O painel não oferece a integração do GTK com leitores de tela. Não habilite a opção bench na instalação normal.

## Desempenho

Medições locais da versão anterior em C e desta versão em Rust. Os valores são medianas de duas execuções para seleção e área de transferência e três para painel e PNG. Os [dados completos](medicoes.csv) incluem as amostras individuais.

| Etapa | RAM C | RAM Rust | CPU C | CPU Rust |
|---|---:|---:|---:|---:|
| Painel aberto | 31.264 KiB | 108 KiB | 0% | 0% |
| Seleção parada | 64 KiB | 38 KiB | 0% | 0% |
| Arraste | 64 KiB | 38 KiB | 0,66% | 0,47% |
| PNG 300 × 200 | 4.416 KiB | 516 KiB | 8,74 ms | 4,37 ms |
| PNG 1000 × 700 | 4.284 KiB | 544 KiB | 31,48 ms | 19,54 ms |
| PNG 1920 × 1200 | 4.196 KiB | 720 KiB | 66,96 ms | 30,38 ms |
| Cópia em repouso | 62 KiB | 36 KiB | 0% | 0% |

A abertura do painel consumiu 198,67 ms de CPU em C e 4,05 ms em Rust. O teste de arraste foi simulado em KWin virtual a 1024 × 768. O percentual refere-se a um núcleo. A RAM é o RSS do processo, com pico para PNG. Os tempos medem CPU, não latência. O conteúdo da tela variou. Os números excluem o KWin e o cache do sistema. A troca do GTK por Wayland direto também influencia os resultados.
