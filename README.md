# Unjam

Um player de Spotify para Windows, feito em Rust, com uma fila de Jam que não some.

- Toca sozinho, com o Spotify fechado.
- Cria e encerra a Jam, e mostra a fila de verdade: o que você pediu fica separado do que vem depois.
- 15 temas, cor de destaque livre, céu estrelado e disco de vinil.
- Playlists na ordem que você quiser.

## Baixar

1. Baixe o **[Unjam.exe](https://github.com/Khaelzk/unjam/releases/latest/download/Unjam.exe)** e abra.
2. Se o Windows mostrar um aviso azul, clique em **Mais informações** e em **Executar assim mesmo**. Ele aparece porque o programa não tem assinatura digital.
3. Siga o passo a passo que abre na tela. Ele mostra, com imagens, como criar as suas chaves no site do Spotify.

Você precisa do Windows 10 ou 11 (64 bits), de uma conta **Spotify Premium** e do Spotify instalado no PC.

Para atualizar, clique na seta no alto do app. Ele avisa quando sai uma versão nova.

## Seus dados

O login e as chaves ficam só no seu PC, em `%APPDATA%\spotirust` e `%LOCALAPPDATA%\Unjam`. Não mande essas pastas para ninguém: elas dão acesso à sua conta.

## Compilar

Com o [Rust](https://rustup.rs) instalado:

```
cargo run --release
```

## Créditos

- Cores e ideias de efeitos: [Spicetify Themes](https://github.com/spicetify/spicetify-themes) ([licença](ui/Temas-licenca.txt)).
- Ícones dos painéis: [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons), da Microsoft ([licença](ui/Fluent-licenca.txt)).
- Letra: [Inter](https://rsms.me/inter/) ([licença](ui/Inter-licenca.txt)).

## Licença

[GPL-3.0](LICENSE) ou posterior. Você pode usar, copiar e mudar o Unjam. Se distribuir a sua versão, ela precisa ter a mesma licença e o código aberto.

O Unjam não é feito pelo Spotify nem tem ligação com ele.
