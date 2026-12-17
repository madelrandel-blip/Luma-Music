//! Géneros entre los que elige el usuario la primera vez y artistas que los
//! representan. La lista es de Luma: el catálogo solo aporta las fotos.

#[derive(Debug, PartialEq, Eq)]
pub struct Genre {
    /// Se guarda en la biblioteca: no debe cambiar.
    pub key: &'static str,
    pub name: &'static str,
    pub artists: [&'static str; 8],
}

macro_rules! genres {
    ($($key:literal $name:literal [$($artist:literal),*];)*) => {
        pub const GENRES: &[Genre] = &[$(Genre {
            key: $key,
            name: $name,
            artists: [$($artist),*],
        }),*];
    };
}

genres! {
    "pop" "Pop" ["Taylor Swift", "Dua Lipa", "Ed Sheeran", "Ariana Grande", "Bruno Mars", "Billie Eilish", "Harry Styles", "Sabrina Carpenter"];
    "reggaeton" "Reguetón" ["Bad Bunny", "KAROL G", "Daddy Yankee", "Feid", "J Balvin", "Ozuna", "Rauw Alejandro", "Don Omar"];
    "pop-latino" "Pop latino" ["Shakira", "Sebastián Yatra", "Camilo", "Morat", "Danna", "Reik", "Carlos Rivera", "Ha*Ash"];
    "regional" "Regional mexicano" ["Carín León", "Peso Pluma", "Grupo Frontera", "Christian Nodal", "Fuerza Regida", "Banda MS", "Junior H", "Natanael Cano"];
    "rock" "Rock" ["Queen", "Guns N' Roses", "AC/DC", "Nirvana", "Red Hot Chili Peppers", "The Beatles", "Linkin Park", "Pink Floyd"];
    "rock-espanol" "Rock en español" ["Soda Stereo", "Caifanes", "Maná", "Café Tacvba", "Enanitos Verdes", "Zoé", "Héroes del Silencio", "Los Fabulosos Cadillacs"];
    "hip-hop" "Hip hop y rap" ["Drake", "Kendrick Lamar", "Eminem", "Juice WRLD", "Travis Scott", "J. Cole", "Post Malone", "Canserbero"];
    "bachata" "Bachata" ["Romeo Santos", "Aventura", "Prince Royce", "Monchy & Alexandra", "Juan Luis Guerra 4.40", "Frank Reyes", "Zacarías Ferreira", "Xtreme"];
    "cumbia" "Cumbia" ["Los Ángeles Azules", "Grupo Cañaveral", "La Sonora Dinamita", "Selena", "Los Ángeles de Charly", "Raymix", "Aniceto Molina", "Rayito Colombiano"];
    "salsa" "Salsa" ["Marc Anthony", "Héctor Lavoe", "Willie Colón", "Celia Cruz", "Oscar D'León", "Joe Arroyo", "Gilberto Santa Rosa", "Rubén Blades"];
    "baladas" "Baladas" ["Luis Miguel", "José José", "Juan Gabriel", "Rocío Dúrcal", "Camilo Sesto", "Ana Gabriel", "Ricardo Montaner", "Laura Pausini"];
    "electronica" "Electrónica" ["Daft Punk", "Calvin Harris", "Avicii", "David Guetta", "Martin Garrix", "Marshmello", "Kygo", "Skrillex"];
    "indie" "Indie y alternativo" ["Arctic Monkeys", "Tame Impala", "The Neighbourhood", "Cigarettes After Sex", "The Strokes", "Lana Del Rey", "Gorillaz", "Foster The People"];
    "rnb" "R&B y soul" ["SZA", "The Weeknd", "Frank Ocean", "Beyoncé", "Daniel Caesar", "Alicia Keys", "Usher", "Giveon"];
    "kpop" "K-pop" ["BTS", "BLACKPINK", "Stray Kids", "TWICE", "NewJeans", "EXO", "LE SSERAFIM", "SEVENTEEN"];
    "metal" "Metal" ["Metallica", "Iron Maiden", "Slipknot", "System Of A Down", "Rammstein", "Black Sabbath", "Megadeth", "Mägo de Oz"];
    "jazz" "Jazz y blues" ["Frank Sinatra", "Louis Armstrong", "Miles Davis", "Ella Fitzgerald", "Norah Jones", "Nina Simone", "B.B. King", "Laufey"];
    "clasica" "Clásica y bandas sonoras" ["Ludovico Einaudi", "Hans Zimmer", "Wolfgang Amadeus Mozart", "Ludwig van Beethoven", "Frédéric Chopin", "Joe Hisaishi", "Yiruma", "John Williams"];
}

pub fn genre(key: &str) -> Option<&'static Genre> {
    GENRES.iter().find(|genre| genre.key == key)
}

#[cfg(test)]
mod tests {
    use super::GENRES;
    use std::collections::HashSet;

    #[test]
    fn keys_are_unique_and_fit_in_an_identifier() {
        let keys: HashSet<_> = GENRES.iter().map(|genre| genre.key).collect();
        assert_eq!(keys.len(), GENRES.len());
        assert!(keys.iter().all(|key| !key.contains([':', ','])));
    }
}
