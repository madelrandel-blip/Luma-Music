//! Textos de la interfaz en el idioma elegido. Las frases se escriben en
//! español y aquí se buscan sus versiones en inglés y portugués.

use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};

static LANGUAGE: AtomicU8 = AtomicU8::new(0);

/// Cambia el idioma de la interfaz: «es», «en» o «pt».
pub fn set_language(code: &str) {
    let index = match code {
        "en" => 1,
        "pt" => 2,
        _ => 0,
    };
    LANGUAGE.store(index, Ordering::Relaxed);
}

/// La frase en el idioma elegido; si no tiene traducción, tal cual.
pub fn t(text: &'static str) -> &'static str {
    match (LANGUAGE.load(Ordering::Relaxed), lookup(text)) {
        (1, Some((english, _))) => english,
        (2, Some((_, portuguese))) => portuguese,
        _ => text,
    }
}

/// Como `t`, para textos que no son fijos, como los de una tabla.
pub fn translate(text: &str) -> &str {
    match (LANGUAGE.load(Ordering::Relaxed), lookup(text)) {
        (1, Some((english, _))) => english,
        (2, Some((_, portuguese))) => portuguese,
        _ => text,
    }
}

/// Como `t`, para frases con huecos: `{nombre}` o `{}`. Los valores van en
/// el orden en que aparecen los huecos en la frase en español.
pub fn fill(template: &'static str, values: &[&dyn Display]) -> String {
    let names = holes(template);
    let mut out = String::new();
    let mut rest = t(template);
    let mut unnamed = 0;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|end| start + end) else {
            break;
        };
        out.push_str(&rest[..start]);
        let name = &rest[start + 1..end];
        let index = if name.is_empty() {
            let nth = names
                .iter()
                .enumerate()
                .filter(|(_, n)| n.is_empty())
                .nth(unnamed);
            unnamed += 1;
            nth.map(|(index, _)| index)
        } else {
            names.iter().position(|n| *n == name)
        };
        match index.and_then(|index| values.get(index)) {
            Some(value) => out.push_str(&value.to_string()),
            None => out.push_str(&rest[start..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn holes(template: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|end| start + end) else {
            break;
        };
        names.push(&rest[start + 1..end]);
        rest = &rest[end + 1..];
    }
    names
}

fn lookup(text: &str) -> Option<(&'static str, &'static str)> {
    match text {
        "Mostrar menos" => Some(("Show less", "Mostrar menos")),
        "Ver más" => Some(("See more", "Ver mais")),
        "Populares" => Some(("Popular", "Populares")),
        "No se pudieron cargar más canciones" => Some((
            "Couldn't load more songs",
            "Não foi possível carregar mais músicas",
        )),
        "Discografía" => Some(("Discography", "Discografia")),
        "Mostrar todo" => Some(("Show all", "Mostrar tudo")),
        "Copiar enlace" => Some(("Copy link", "Copiar link")),
        "Añadir a la cola" => Some(("Add to queue", "Adicionar à fila")),
        "Añadir a una lista" => Some(("Add to playlist", "Adicionar a uma playlist")),
        "Quitar de favoritas" => Some(("Remove from favorites", "Remover dos favoritos")),
        "Guardar en favoritas" => Some(("Save to favorites", "Salvar nos favoritos")),
        "Quitar de esta lista" => Some(("Remove from this playlist", "Remover desta playlist")),
        "Apagado automático" => Some(("Sleep timer", "Desligamento automático")),
        "Reproducir a continuación" => Some(("Play next", "Tocar em seguida")),
        "Quitar de la cola" => Some(("Remove from queue", "Remover da fila")),
        "Ir a la radio de la canción" => Some(("Go to song radio", "Ir para a rádio da música")),
        "Ir al artista" => Some(("Go to artist", "Ir para o artista")),
        "Ir al disco" => Some(("Go to album", "Ir para o álbum")),
        "Dejar de seguir" => Some(("Unfollow", "Deixar de seguir")),
        "Seguir" => Some(("Follow", "Seguir")),
        "Quitar de tu biblioteca" => {
            Some(("Remove from your library", "Remover da sua biblioteca"))
        }
        "Guardar en tu biblioteca" => Some(("Save to your library", "Salvar na sua biblioteca")),
        "Reproducir" => Some(("Play", "Tocar")),
        "Ir a la radio del artista" => Some(("Go to artist radio", "Ir para a rádio do artista")),
        "Añadir a otra lista" => Some(("Add to another playlist", "Adicionar a outra playlist")),
        "Editar lista" => Some(("Edit playlist", "Editar playlist")),
        "Borrar lista" => Some(("Delete playlist", "Excluir playlist")),
        "Crear una lista" => Some(("Create a playlist", "Criar uma playlist")),
        "Importar una carpeta" => Some(("Import a folder", "Importar uma pasta")),
        "Editar perfil" => Some(("Edit profile", "Editar perfil")),
        "Cambiar foto" => Some(("Change photo", "Alterar foto")),
        "Quitar foto" => Some(("Remove photo", "Remover foto")),
        "Sonará a continuación" => Some(("Playing next", "Vai tocar em seguida")),
        "Añadida a la cola" => Some(("Added to queue", "Adicionada à fila")),
        "{count} canciones añadidas a la cola" => Some((
            "{count} songs added to queue",
            "{count} músicas adicionadas à fila",
        )),
        "Enlace copiado" => Some(("Link copied", "Link copiado")),
        "Temporizador desactivado" => Some(("Timer off", "Temporizador desativado")),
        "La música se parará en {minutes} minutos" => Some((
            "Music will stop in {minutes} minutes",
            "A música vai parar em {minutes} minutos",
        )),
        "La música se parará al acabar esta canción" => Some((
            "Music will stop after this song",
            "A música vai parar ao fim desta música",
        )),
        "Esta lista está vacía" => Some(("This playlist is empty", "Esta playlist está vazia")),
        "No hay canciones que reproducir" => {
            Some(("No songs to play", "Não há músicas para tocar"))
        }
        "No se pudieron cargar las canciones" => Some((
            "Couldn't load the songs",
            "Não foi possível carregar as músicas",
        )),
        "Radio en marcha" => Some(("Radio started", "Rádio iniciada")),
        "Temporizador: música en pausa" => {
            Some(("Timer: music paused", "Temporizador: música pausada"))
        }
        "Lista nueva" => Some(("New playlist", "Nova playlist")),
        "1 hora" => Some(("1 hour", "1 hora")),
        "{minutes} minutos" => Some(("{minutes} minutes", "{minutes} minutos")),
        "Al acabar esta canción" => Some(("After this song", "Ao fim desta música")),
        "Desactivar" => Some(("Turn off", "Desativar")),
        "Elegir imagen" => Some(("Choose image", "Escolher imagem")),
        "Esa imagen no se puede abrir." => Some((
            "That image can't be opened.",
            "Essa imagem não pode ser aberta.",
        )),
        "No se pudo guardar la imagen." => Some((
            "Couldn't save the image.",
            "Não foi possível salvar a imagem.",
        )),
        "Girar" => Some(("Rotate", "Girar")),
        "Editar imagen" => Some(("Edit image", "Editar imagem")),
        "Cerrar" => Some(("Close", "Fechar")),
        "Reiniciar" => Some(("Reset", "Redefinir")),
        "Cancelar" => Some(("Cancel", "Cancelar")),
        "Aplicar" => Some(("Apply", "Aplicar")),
        "No se encontraron más canciones" => {
            Some(("No more songs found", "Não foram encontradas mais músicas"))
        }
        "Hecho para ti" => Some(("Made for you", "Feito para você")),
        "Escuchado hace poco" => Some(("Recently played", "Ouvidas recentemente")),
        "Lo que más escuchas este mes" => {
            Some(("Your top this month", "O que você mais ouve este mês"))
        }
        "Tus favoritas" => Some(("Your favorites", "Suas favoritas")),
        "No se pudieron cargar las recomendaciones." => Some((
            "Couldn't load recommendations.",
            "Não foi possível carregar as recomendações.",
        )),
        "Para empezar" => Some(("To get started", "Para começar")),
        "Recién salido" => Some(("New releases", "Lançamentos")),
        "Navegar" => Some(("Navigate", "Navegar")),
        "Intro" => Some(("Enter", "Enter")),
        "Buscar" => Some(("Search", "Buscar")),
        "Búsquedas recientes" => Some(("Recent searches", "Buscas recentes")),
        "Borrar todo" => Some(("Clear all", "Limpar tudo")),
        "Quitar" => Some(("Remove", "Remover")),
        "Reintentar" => Some(("Retry", "Tentar de novo")),
        "Sigue escuchando" => Some(("Keep listening", "Continue ouvindo")),
        "¡Comencemos!" => Some(("Let's get started!", "Vamos começar!")),
        "Encuentra tu primera canción" => {
            Some(("Find your first song", "Encontre sua primeira música"))
        }
        "Busca por artista, disco o título." => Some((
            "Search by artist, album or title.",
            "Busque por artista, álbum ou título.",
        )),
        "Pausar" => Some(("Pause", "Pausar")),
        "Retroceder" => Some(("Back", "Voltar")),
        "Avanzar" => Some(("Forward", "Avançar")),
        "Plegar tu biblioteca" => Some(("Collapse your library", "Recolher sua biblioteca")),
        "Desplegar tu biblioteca" => Some(("Expand your library", "Expandir sua biblioteca")),
        "Canciones favoritas" => Some(("Liked songs", "Músicas favoritas")),
        "Crear una lista o importar una carpeta" => Some((
            "Create a playlist or import a folder",
            "Criar uma playlist ou importar uma pasta",
        )),
        "Lista • {}" => Some(("Playlist • {}", "Playlist • {}")),
        "Artista" => Some(("Artist", "Artista")),
        "Disco" => Some(("Album", "Álbum")),
        "Lista" => Some(("Playlist", "Playlist")),
        "Tu biblioteca" => Some(("Your library", "Sua biblioteca")),
        "Ver toda la biblioteca" => Some(("See whole library", "Ver toda a biblioteca")),
        "Artistas" => Some(("Artists", "Artistas")),
        "Listas" => Some(("Playlists", "Playlists")),
        "Tú" => Some(("You", "Você")),
        "{owner} • {}" => Some(("{owner} • {}", "{owner} • {}")),
        "Lista • " => Some(("Playlist • ", "Playlist •")),
        "Pulsa el corazón de una canción y la encontrarás aquí." => Some((
            "Tap a song's heart and you'll find it here.",
            "Toque no coração de uma música e ela aparecerá aqui.",
        )),
        "Reproducir mezclado" => Some(("Shuffle play", "Tocar no aleatório")),
        "¿Qué quieres reproducir?" => {
            Some(("What do you want to play?", "O que você quer ouvir?"))
        }
        "Tu nombre" => Some(("Your name", "Seu nome")),
        "Nombre de la lista" => Some(("Playlist name", "Nome da playlist")),
        "{} elementos" => Some(("{} items", "{} itens")),
        "«{}» no está disponible" => {
            Some(("\"{}\" isn't available", "\"{}\" não está disponível"))
        }
        "Atrás" => Some(("Back", "Voltar")),
        "Adelante" => Some(("Forward", "Avançar")),
        "Inicio" => Some(("Home", "Início")),
        "Borrar" => Some(("Clear", "Limpar")),
        "Explorar" => Some(("Explore", "Explorar")),
        "Buscando la letra…" => Some(("Looking for lyrics…", "Procurando a letra…")),
        "No encontramos la letra de esta canción." => Some((
            "We couldn't find lyrics for this song.",
            "Não encontramos a letra desta música.",
        )),
        "Cerrar letra" => Some(("Close lyrics", "Fechar letra")),
        "Espacio" => Some(("Space", "Espaço")),
        "Reproducir o pausar" => Some(("Play or pause", "Tocar ou pausar")),
        "Canción siguiente" => Some(("Next song", "Próxima música")),
        "Canción anterior" => Some(("Previous song", "Música anterior")),
        "Volver a la página anterior" => Some(("Go to previous page", "Voltar à página anterior")),
        "Cambiar el zoom" => Some(("Change zoom", "Alterar o zoom")),
        "Cerrar la letra o el menú" => Some(("Close lyrics or menu", "Fechar a letra ou o menu")),
        "Recientes" => Some(("Recent", "Recentes")),
        "Perfil" => Some(("Profile", "Perfil")),
        "Ayuda" => Some(("Help", "Ajuda")),
        "Sesión privada" => Some(("Private session", "Sessão privada")),
        "Activada" => Some(("On", "Ativada")),
        "Configuración" => Some(("Settings", "Configurações")),
        "Salir de Luma" => Some(("Quit Luma", "Sair do Luma")),
        "Atajos" => Some(("Shortcuts", "Atalhos")),
        "Dudas frecuentes" => Some(("FAQ", "Dúvidas frequentes")),
        "Una canción no suena" => Some(("A song won't play", "Uma música não toca")),
        "Comprueba la conexión y vuelve a pulsarla. Algunas no están disponibles en todos los países." => {
            Some((
                "Check your connection and tap it again. Some aren't available in every country.",
                "Verifique a conexão e toque nela de novo. Algumas não estão disponíveis em todos os países.",
            ))
        }
        "La letra no avanza" => Some(("The lyrics don't move", "A letra não avança")),
        "Solo lo hace cuando la letra encontrada está sincronizada con esa versión de la canción." => {
            Some((
                "It only does when the lyrics found are synced with that version of the song.",
                "Só avança quando a letra encontrada está sincronizada com essa versão da música.",
            ))
        }
        "¿Cómo ordeno una lista mía?" => Some((
            "How do I reorder my playlist?",
            "Como ordeno uma playlist minha?",
        )),
        "Arrastra una canción sobre otra. Para cambiarle el nombre a la lista, pulsa su título." => {
            Some((
                "Drag a song onto another. To edit the playlist, click its title.",
                "Arraste uma música sobre outra. Para editar a playlist, clique no título.",
            ))
        }
        "¿Dónde están mis datos?" => Some(("Where is my data?", "Onde estão meus dados?")),
        "Tu nombre, foto, listas, favoritas y recientes se guardan solo en este equipo." => Some((
            "Your name, photo, playlists, favorites and history are only saved on this computer.",
            "Seu nome, foto, playlists, favoritas e recentes ficam salvos só neste computador.",
        )),
        "Nada en la cola" => Some(("Nothing in queue", "Nada na fila")),
        "Elige algo en Luma" => Some(("Pick something in Luma", "Escolha algo no Luma")),
        "Abrir Luma" => Some(("Open Luma", "Abrir o Luma")),
        "Anterior" => Some(("Previous", "Anterior")),
        "Siguiente" => Some(("Next", "Próxima")),
        "Cargando…" => Some(("Loading…", "Carregando…")),
        "Mostrar más" => Some(("Show more", "Mostrar mais")),
        "Más filtros" => Some(("More filters", "Mais filtros")),
        "Filtros anteriores" => Some(("Previous filters", "Filtros anteriores")),
        "Siguiendo" => Some(("Following", "Seguindo")),
        "En tu biblioteca" => Some(("In your library", "Na sua biblioteca")),
        "Guardar" => Some(("Save", "Salvar")),
        "Más opciones" => Some(("More options", "Mais opções")),
        "Aquí verás tus canciones favoritas y lo que guardes." => Some((
            "Your liked songs and what you save will show up here.",
            "Aqui você verá suas músicas favoritas e o que salvar.",
        )),
        "Tus listas" => Some(("Your playlists", "Suas playlists")),
        "Guardado" => Some(("Saved", "Salvo")),
        "Favoritas" => Some(("Favorites", "Favoritas")),
        "Título" => Some(("Title", "Título")),
        "Álbum" => Some(("Album", "Álbum")),
        "Duración" => Some(("Duration", "Duração")),
        "Favorita" => Some(("Liked", "Favorita")),
        "Elige una canción y aparecerá aquí." => Some((
            "Pick a song and it'll show up here.",
            "Escolha uma música e ela aparecerá aqui.",
        )),
        "A continuación" => Some(("Up next", "A seguir")),
        "Muestra de la letra" => Some(("Lyrics preview", "Prévia da letra")),
        "Mostrar letra" => Some(("Show lyrics", "Mostrar letra")),
        "Cola" => Some(("Queue", "Fila")),
        "Estás escuchando" => Some(("Now playing", "Você está ouvindo")),
        "Luma añadirá canciones parecidas." => Some((
            "Luma will add similar songs.",
            "O Luma vai adicionar músicas parecidas.",
        )),
        "No hay más canciones en la cola." => {
            Some(("No more songs in queue.", "Não há mais músicas na fila."))
        }
        "Vaciar" => Some(("Clear", "Esvaziar")),
        "Siguiente en la cola" => Some(("Next in queue", "Próxima na fila")),
        "Buscando el audio…" => Some(("Finding the audio…", "Buscando o áudio…")),
        "Letra" => Some(("Lyrics", "Letra")),
        "Mini reproductor" => Some(("Mini player", "Miniplayer")),
        "Pantalla completa" => Some(("Full screen", "Tela cheia")),
        "Silenciar" => Some(("Mute", "Silenciar")),
        "Activar el sonido" => Some(("Unmute", "Ativar o som")),
        "Mezclar" => Some(("Shuffle", "Aleatório")),
        "Repetir" => Some(("Repeat", "Repetir")),
        "1 canción" => Some(("1 song", "1 música")),
        "{count} canciones" => Some(("{count} songs", "{count} músicas")),
        "Canciones del equipo" => Some(("Songs on this computer", "Músicas do computador")),
        "Usar esta carpeta" => Some(("Use this folder", "Usar esta pasta")),
        "Leyendo las canciones de la carpeta…" => Some((
            "Reading songs from the folder…",
            "Lendo as músicas da pasta…",
        )),
        "Nombre" => Some(("Name", "Nome")),
        "Color" => Some(("Color", "Cor")),
        "Quitar portada" => Some(("Remove cover", "Remover capa")),
        "Leer las subcarpetas" => Some(("Include subfolders", "Ler as subpastas")),
        "Cambiar carpeta" => Some(("Change folder", "Alterar pasta")),
        "Crear" => Some(("Create", "Criar")),
        "Importar esta carpeta" => Some(("Import this folder", "Importar esta pasta")),
        "«{}» borrada" => Some(("\"{}\" deleted", "\"{}\" excluída")),
        "Quitada de «{}»" => Some(("Removed from \"{}\"", "Removida de \"{}\"")),
        "Ya estaban en «{}»" => Some(("Already in \"{}\"", "Já estavam em \"{}\"")),
        "Añadida a «{}»" => Some(("Added to \"{}\"", "Adicionada a \"{}\"")),
        "{added} canciones añadidas a «{}»" => Some((
            "{added} songs added to \"{}\"",
            "{added} músicas adicionadas a \"{}\"",
        )),
        "Esta lista ya no existe." => Some((
            "This playlist no longer exists.",
            "Esta playlist não existe mais.",
        )),
        "Pulsa otra vez para borrarla" => {
            Some(("Click again to delete it", "Clique de novo para excluí-la"))
        }
        "Todavía está vacía. Busca una canción y pulsa su botón +." => Some((
            "It's still empty. Search for a song and click its + button.",
            "Ainda está vazia. Busque uma música e clique no botão +.",
        )),
        "Buscar canciones" => Some(("Search songs", "Buscar músicas")),
        "Novedades" => Some(("What's new", "Novidades")),
        "Amigos" => Some(("Friends", "Amigos")),
        "Tu perfil" => Some(("Your profile", "Seu perfil")),
        "Escribe tu nombre" => Some(("Write your name", "Escreva seu nome")),
        "Elige una foto" => Some(("Choose a photo", "Escolha uma foto")),
        "Escucha cinco canciones" => Some(("Listen to five songs", "Ouça cinco músicas")),
        "Marca una canción como favorita" => {
            Some(("Like a song", "Marque uma música como favorita"))
        }
        "Guarda un artista, disco o lista" => Some((
            "Save an artist, album or playlist",
            "Salve um artista, álbum ou playlist",
        )),
        "Primeros pasos: {done} de {}" => Some((
            "First steps: {done} of {}",
            "Primeiros passos: {done} de {}",
        )),
        "No se pudieron cargar las novedades." => Some((
            "Couldn't load what's new.",
            "Não foi possível carregar as novidades.",
        )),
        "Pon una canción para compartirla." => Some((
            "Play a song to share it.",
            "Toque uma música para compartilhá-la.",
        )),
        "Artistas principales este mes" => {
            Some(("Top artists this month", "Principais artistas do mês"))
        }
        "Canciones principales este mes" => {
            Some(("Top songs this month", "Principais músicas do mês"))
        }
        "Escucha música y aquí verás tus artistas y canciones del mes." => Some((
            "Listen to music and you'll see your artists and songs of the month here.",
            "Ouça música e aqui você verá seus artistas e músicas do mês.",
        )),
        "Solo visibles para ti" => Some(("Only visible to you", "Visíveis só para você")),
        "{following} siguiendo • {lists} {}" => Some((
            "{following} following • {lists} {}",
            "{following} seguindo • {lists} {}",
        )),
        "Detalles del perfil" => Some(("Profile details", "Detalhes do perfil")),
        "Tu nombre, tu foto y tu portada se guardan solo en este equipo." => Some((
            "Your name, photo and banner are only saved on this computer.",
            "Seu nome, foto e capa ficam salvos só neste computador.",
        )),
        "Cambiar portada" => Some(("Change banner", "Alterar capa")),
        "Elegir portada" => Some(("Choose banner", "Escolher capa")),
        "Canciones" => Some(("Songs", "Músicas")),
        "Canción" => Some(("Song", "Música")),
        "Vídeo" => Some(("Video", "Vídeo")),
        "Episodio" => Some(("Episode", "Episódio")),
        "Sencillo" => Some(("Single", "Single")),
        "Todo" => Some(("All", "Tudo")),
        "Con {}" => Some(("With {}", "Com {}")),
        "No hay resultados. Prueba con otras palabras." => Some((
            "No results. Try other words.",
            "Sem resultados. Tente outras palavras.",
        )),
        "Con {name}" => Some(("With {name}", "Com {name}")),
        "Perfiles" => Some(("Profiles", "Perfis")),
        "Brasil" => Some(("Brazil", "Brasil")),
        "España" => Some(("Spain", "Espanha")),
        "Estados Unidos" => Some(("United States", "Estados Unidos")),
        "México" => Some(("Mexico", "México")),
        "Perú" => Some(("Peru", "Peru")),
        "Sin correcciones" => Some(("Flat", "Sem ajustes")),
        "Más graves" => Some(("Bass boost", "Mais graves")),
        "Más agudos" => Some(("Treble boost", "Mais agudos")),
        "Voces" => Some(("Vocal", "Vozes")),
        "Fiesta" => Some(("Party", "Festa")),
        "Suave" => Some(("Soft", "Suave")),
        "Personalizado" => Some(("Custom", "Personalizado")),
        "Idioma y país" => Some(("Language and country", "Idioma e país")),
        "Idioma" => Some(("Language", "Idioma")),
        "Los menús de Luma y los títulos del catálogo." => Some((
            "Luma's menus and catalog titles.",
            "Os menus do Luma e os títulos do catálogo.",
        )),
        "País" => Some(("Country", "País")),
        "Decide qué recomendaciones y novedades ves." => Some((
            "Decides which recommendations and releases you see.",
            "Define quais recomendações e novidades você vê.",
        )),
        "Tus gustos" => Some(("Your taste", "Seus gostos")),
        "Géneros y artistas favoritos" => Some((
            "Favorite genres and artists",
            "Gêneros e artistas favoritos",
        )),
        "Con ellos prepara Luma las mezclas del inicio." => Some((
            "Luma uses them for the mixes on Home.",
            "O Luma usa eles nas mixes do início.",
        )),
        "Elegir de nuevo" => Some(("Choose again", "Escolher de novo")),
        "Autoplay" => Some(("Autoplay", "Reprodução automática")),
        "Seguir con canciones parecidas" => Some((
            "Keep playing similar songs",
            "Continuar com músicas parecidas",
        )),
        "Cuando se acabe la cola, Luma pondrá música similar." => Some((
            "When the queue ends, Luma will play similar music.",
            "Quando a fila acabar, o Luma vai tocar músicas parecidas.",
        )),
        "Visualización" => Some(("Display", "Exibição")),
        "Biblioteca desplegada" => Some(("Expanded library", "Biblioteca expandida")),
        "Muestra los nombres junto a las carátulas de la izquierda." => Some((
            "Shows names next to the covers on the left.",
            "Mostra os nomes ao lado das capas à esquerda.",
        )),
        "Mostrar el panel de la canción al reproducir" => Some((
            "Show the song panel when playing",
            "Mostrar o painel da música ao tocar",
        )),
        "Avisar de nuevos lanzamientos" => Some((
            "Notify about new releases",
            "Avisar sobre novos lançamentos",
        )),
        "El punto azul de la campana." => {
            Some(("The blue dot on the bell.", "O ponto azul do sino."))
        }
        "Nivel de zoom" => Some(("Zoom level", "Nível de zoom")),
        "También puedes cambiarlo con Ctrl y + o Ctrl y −." => Some((
            "You can also change it with Ctrl and + or Ctrl and −.",
            "Você também pode mudar com Ctrl e + ou Ctrl e −.",
        )),
        "Sonido" => Some(("Sound", "Som")),
        "Igualar el volumen" => Some(("Normalize volume", "Normalizar o volume")),
        "Todas las canciones suenan igual de fuertes." => Some((
            "All songs play equally loud.",
            "Todas as músicas tocam com o mesmo volume.",
        )),
        "Audio mono" => Some(("Mono audio", "Áudio mono")),
        "Los dos altavoces reproducen lo mismo." => Some((
            "Both speakers play the same.",
            "Os dois alto-falantes tocam o mesmo.",
        )),
        "Ecualizador" => Some(("Equalizer", "Equalizador")),
        "Valores predefinidos" => Some(("Presets", "Predefinições")),
        "Privacidad" => Some(("Privacy", "Privacidade")),
        "Lo que escuches no entra en Recientes ni en tu perfil. Termina al cerrar Luma." => Some((
            "What you play won't show in Recent or your profile. Ends when you close Luma.",
            "O que você ouvir não entra em Recentes nem no seu perfil. Termina ao fechar o Luma.",
        )),
        "Borra lo último que escuchaste y lo más escuchado de tu perfil." => Some((
            "Clears your recent and most played from your profile.",
            "Apaga o que você ouviu por último e o mais ouvido do seu perfil.",
        )),
        "Pulsa otra vez" => Some(("Click again", "Clique de novo")),
        "Ventana" => Some(("Window", "Janela")),
        "El botón Cerrar minimiza la ventana" => Some((
            "The Close button minimizes the window",
            "O botão Fechar minimiza a janela",
        )),
        "Para salir del todo, usa el menú de tu perfil." => Some((
            "To quit completely, use your profile menu.",
            "Para sair de vez, use o menu do seu perfil.",
        )),
        "Rendimiento" => Some(("Performance", "Desempenho")),
        "Almacenamiento" => Some(("Storage", "Armazenamento")),
        "Ahorro de datos" => Some(("Data saver", "Economia de dados")),
        "Descarga las canciones a 49 kbps en vez de 130. Gastan menos, pero suenan más apagadas." => {
            Some((
                "Downloads songs at 49 kbps instead of 130. Uses less data, but sounds duller.",
                "Baixa as músicas a 49 kbps em vez de 130. Gasta menos, mas soa mais abafado.",
            ))
        }
        "Espacio máximo para canciones" => {
            Some(("Maximum space for songs", "Espaço máximo para músicas"))
        }
        "Lo escuchado se guarda para que empiece al instante." => Some((
            "What you play is saved so it starts instantly.",
            "O que você ouve fica salvo para começar na hora.",
        )),
        "Canciones guardadas: {} MB" => Some(("Saved songs: {} MB", "Músicas salvas: {} MB")),
        "Se vuelven a descargar cuando las escuches." => Some((
            "They download again when you play them.",
            "Elas são baixadas de novo quando você ouvir.",
        )),
        "Borrar caché" => Some(("Clear cache", "Limpar cache")),
        "Ubicación" => Some(("Location", "Local")),
        "Abrir carpeta" => Some(("Open folder", "Abrir pasta")),
        "Luma se dibuja con {}." => Some(("Luma is drawn with {}.", "O Luma é desenhado com {}.")),
        "Luma se dibuja con el procesador, que va más lento." => Some((
            "Luma is drawn with the processor, which is slower.",
            "O Luma é desenhado com o processador, que é mais lento.",
        )),
        "Usar la aceleración por hardware" => {
            Some(("Use hardware acceleration", "Usar aceleração por hardware"))
        }
        "El cambio se aplica al volver a abrir Luma" => Some((
            "The change applies when Luma reopens",
            "A mudança vale ao abrir o Luma de novo",
        )),
        "La música se detendrá un momento." => Some((
            "Music will stop for a moment.",
            "A música vai parar por um momento.",
        )),
        "Reiniciar Luma" => Some(("Restart Luma", "Reiniciar o Luma")),
        "No" => Some(("No", "Não")),
        "Sí, minimizada" => Some(("Yes, minimized", "Sim, minimizado")),
        "Sí" => Some(("Yes", "Sim")),
        "Abrir Luma al iniciar sesión en el equipo" => Some((
            "Open Luma when signing in to the computer",
            "Abrir o Luma ao entrar no computador",
        )),
        "Windows no permitió cambiar el arranque" => Some((
            "Windows didn't allow changing startup",
            "O Windows não permitiu mudar a inicialização",
        )),
        "Predeterminada del sistema" => Some(("System default", "Padrão do sistema")),
        "No conectada" => Some(("Not connected", "Não conectada")),
        "Buscando…" => Some(("Searching…", "Procurando…")),
        "Salida de audio" => Some(("Audio output", "Saída de áudio")),
        "Si la elegida no está conectada, se usa la predeterminada." => Some((
            "If the chosen one isn't connected, the default is used.",
            "Se a escolhida não estiver conectada, usa-se a padrão.",
        )),
        "Fundido entre canciones" => Some(("Crossfade", "Transição entre músicas")),
        "Una se apaga mientras empieza la siguiente." => Some((
            "One fades out as the next one starts.",
            "Uma some enquanto a próxima começa.",
        )),
        "Restablecer" => Some(("Reset", "Restaurar")),
        "Solo disponible en Windows" => {
            Some(("Only available on Windows", "Disponível só no Windows"))
        }
        "Busca a un artista" => Some(("Search for an artist", "Busque um artista")),
        "Mezcla de {}" => Some(("{} mix", "Mix de {}")),
        "Uno de tus géneros favoritos" => Some((
            "One of your favorite genres",
            "Um dos seus gêneros favoritos",
        )),
        "Te damos la bienvenida a Luma" => Some(("Welcome to Luma", "Boas-vindas ao Luma")),
        "Primero, ¿cómo te llamas? Tu nombre y tu foto se quedan en este equipo." => Some((
            "First, what's your name? Your name and photo stay on this computer.",
            "Primeiro, qual é o seu nome? Seu nome e sua foto ficam neste computador.",
        )),
        "¿Qué música te gusta?" => Some(("What music do you like?", "Que música você curte?")),
        "Elige tus géneros favoritos. En el siguiente paso podrás elegir artistas." => Some((
            "Pick your favorite genres. Next you can pick artists.",
            "Escolha seus gêneros favoritos. No próximo passo você poderá escolher artistas.",
        )),
        "Elige a tus artistas favoritos" => Some((
            "Pick your favorite artists",
            "Escolha seus artistas favoritos",
        )),
        "Los seguirás y con ellos Luma preparará tus mezclas." => Some((
            "You'll follow them and Luma will build your mixes with them.",
            "Você vai segui-los e o Luma vai montar suas mixes com eles.",
        )),
        "{chosen} elegidos" => Some(("{chosen} chosen", "{chosen} escolhidos")),
        "Elige al menos 1 más, sea género o artista" => Some((
            "Pick at least 1 more, genre or artist",
            "Escolha pelo menos mais 1, gênero ou artista",
        )),
        "Elige al menos {left}, entre géneros y artistas" => Some((
            "Pick at least {left}, genres or artists",
            "Escolha pelo menos {left}, entre gêneros e artistas",
        )),
        "Empezar" => Some(("Start", "Começar")),
        "Continuar" => Some(("Continue", "Continuar")),
        "Puedes dejarlo en blanco y cambiarlo cuando quieras." => Some((
            "You can leave it blank and change it anytime.",
            "Você pode deixar em branco e mudar quando quiser.",
        )),
        "Buscando artistas para ti…" => {
            Some(("Finding artists for you…", "Procurando artistas para você…"))
        }
        "No hay artistas con ese nombre." => Some((
            "No artists with that name.",
            "Não há artistas com esse nome.",
        )),
        "No se pudieron cargar. Revisa tu conexión a internet." => Some((
            "Couldn't load. Check your internet connection.",
            "Não foi possível carregar. Verifique sua conexão.",
        )),
        "Tu mezcla" => Some(("Your mix", "Sua mix")),
        "Lo que más suena y parecidas" => {
            Some(("Your top songs and similar", "O que mais toca e parecidas"))
        }
        "Mezcla de favoritas" => Some(("Favorites mix", "Mix de favoritas")),
        "Porque escuchaste a {}" => Some(("Because you listened to {}", "Porque você ouviu {}")),
        "Discos de tus artistas" => Some(("Albums from your artists", "Álbuns dos seus artistas")),
        "Mi lista n.º {number}" => Some(("My playlist #{number}", "Minha playlist nº {number}")),
        "Reguetón" => Some(("Reggaeton", "Reggaeton")),
        "Pop latino" => Some(("Latin pop", "Pop latino")),
        "Regional mexicano" => Some(("Regional Mexican", "Regional mexicano")),
        "Rock en español" => Some(("Spanish rock", "Rock em espanhol")),
        "Hip hop y rap" => Some(("Hip hop & rap", "Hip hop e rap")),
        "Electrónica" => Some(("Electronic", "Eletrônica")),
        "Indie y alternativo" => Some(("Indie & alternative", "Indie e alternativo")),
        "Jazz y blues" => Some(("Jazz & blues", "Jazz e blues")),
        "Clásica y bandas sonoras" => {
            Some(("Classical & soundtracks", "Clássica e trilhas sonoras"))
        }
        "Importadas {count} {songs}" => {
            Some(("Imported {count} {songs}", "Importadas {count} {songs}"))
        }
        "Música del equipo" => Some(("Music on this computer", "Música do computador")),
        "Cambiar la portada" => Some(("Change cover", "Alterar capa")),
        "Quitar la portada" => Some(("Remove cover", "Remover capa")),
        "Automático: las carátulas de sus canciones" => Some(("Automatic", "Automático")),
        "Leer de nuevo" => Some(("Read again", "Ler de novo")),
        "Lyrics" => Some(("Lyrics", "Letra")),
        "lista" => Some(("playlist", "playlist")),
        "listas" => Some(("playlists", "playlists")),
        "A partir de tus favoritas" => {
            Some(("Based on your favorites", "A partir das suas favoritas"))
        }
        "{} y artistas parecidos" => Some(("{} and similar artists", "{} e artistas parecidos")),
        "Tema" => Some(("Theme", "Tema")),
        "Los colores de Luma." => Some(("Luma's colors.", "As cores do Luma.")),
        "Según el sistema" => Some(("Use system setting", "Igual ao sistema")),
        "Claro" => Some(("Light", "Claro")),
        "Oscuro" => Some(("Dark", "Escuro")),
        "Full Amoled" => Some(("Full AMOLED", "Full AMOLED")),
        "Hay una versión nueva de Luma" => Some((
            "A new version of Luma is available",
            "Há uma nova versão do Luma",
        )),
        "Luma {new} está lista. Tienes la {current}." => Some((
            "Luma {new} is ready. You have {current}.",
            "O Luma {new} está pronto. Você tem a {current}.",
        )),
        "Descargando… {percent} %" => Some(("Downloading… {percent}%", "Baixando… {percent}%")),
        "No se pudo actualizar: {error}" => Some((
            "Couldn't update: {error}",
            "Não foi possível atualizar: {error}",
        )),
        "Actualizar" => Some(("Update", "Atualizar")),
        "Más tarde" => Some(("Later", "Mais tarde")),
        "Cargar un enlace" => Some(("Load a link", "Carregar um link")),
        "Pega el enlace de una canción, un vídeo o una lista de YouTube o YouTube Music." => {
            Some((
                "Paste a link to a YouTube or YouTube Music song, video or playlist.",
                "Cole o link de uma música, vídeo ou playlist do YouTube ou YouTube Music.",
            ))
        }
        "Enlace de YouTube" => Some(("YouTube link", "Link do YouTube")),
        "Cargar" => Some(("Load", "Carregar")),
        "Cargando el enlace…" => Some(("Loading the link…", "Carregando o link…")),
        "Ese enlace no es de una canción ni de una lista de YouTube." => Some((
            "That link isn't a YouTube song or playlist.",
            "Esse link não é de uma música nem de uma playlist do YouTube.",
        )),
        "No se pudo cargar el enlace." => Some((
            "Couldn't load the link.",
            "Não foi possível carregar o link.",
        )),
        "Lista de YouTube" => Some(("YouTube playlist", "Playlist do YouTube")),
        "Las listas se guardan entre las tuyas; las canciones y los vídeos empiezan a sonar." => {
            Some((
                "Playlists are saved with yours; songs and videos start playing.",
                "As playlists ficam salvas com as suas; músicas e vídeos começam a tocar.",
            ))
        }
        "Restablecer Luma" => Some(("Reset Luma", "Redefinir o Luma")),
        "Borra todos tus datos y Luma se abre como la primera vez." => Some((
            "Deletes all your data and Luma opens like the first time.",
            "Apaga todos os seus dados e o Luma abre como na primeira vez.",
        )),
        "¿Borrar todos tus datos?" => {
            Some(("Delete all your data?", "Apagar todos os seus dados?"))
        }
        "Luma se cerrará y se abrirá como la primera vez. Se borrará:" => Some((
            "Luma will close and open like the first time. This will be deleted:",
            "O Luma vai fechar e abrir como na primeira vez. Será apagado:",
        )),
        "Tu nombre, tu foto y tu portada" => {
            Some(("Your name, photo and banner", "Seu nome, foto e capa"))
        }
        "Tus listas, favoritas y lo guardado" => Some((
            "Your playlists, favorites and saved items",
            "Suas playlists, favoritas e itens salvos",
        )),
        "Lo que escuchaste y tus recomendaciones" => Some((
            "Your listening history and recommendations",
            "O que você ouviu e suas recomendações",
        )),
        "Tus ajustes y las canciones guardadas en el equipo" => Some((
            "Your settings and songs cached on this computer",
            "Suas configurações e as músicas salvas no computador",
        )),
        "No se puede deshacer. Tus archivos de música del equipo no se tocan." => Some((
            "This can't be undone. Your music files on this computer aren't touched.",
            "Não dá para desfazer. Seus arquivos de música do computador não são tocados.",
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sin tocar el idioma: las pruebas corren a la vez.
    #[test]
    fn knows_translations_and_fills_holes() {
        assert_eq!(lookup("Cerrar"), Some(("Close", "Fechar")));
        assert_eq!(lookup("sin traducir"), None);
        assert_eq!(fill("Mezcla de {}", &[&"Rock"]), "Mezcla de Rock");
        let added = fill("{added} canciones añadidas a «{}»", &[&3, &"Mix"]);
        assert_eq!(added, "3 canciones añadidas a «Mix»");
    }

    #[test]
    fn every_translation_keeps_the_holes() {
        let mut text = String::new();
        for line in include_str!("i18n.rs").lines() {
            let Some(rest) = line.trim().strip_prefix('"') else {
                continue;
            };
            if !line.contains("=> Some((") {
                continue;
            }
            text.clear();
            text.push_str(rest);
            let spanish = &text[..text.find("\" =>").unwrap_or(0)];
            let Some((english, portuguese)) = lookup(&spanish.replace("\\\"", "\"")) else {
                continue;
            };
            let mut want = holes(spanish);
            want.sort();
            for other in [english, portuguese] {
                let mut got = holes(other);
                got.sort();
                assert_eq!(got, want, "{spanish}");
            }
        }
    }
}
