//! The voices offered: the English ones of Gradium's voice catalog
//! (`gradium/phonon-voices`, Apache 2.0, at the commit `ptts` 0.8.1 reads by
//! default, `ptts::voice_catalog::DEFAULT_VOICE_CATALOG`), each a 256 KB file
//! downloaded when first used (`files::voice`). Phonon 31m speaks English
//! only, so the catalog's other languages are left out.

#[derive(Debug, PartialEq, Eq)]
pub struct Voice {
    /// The catalog's name, which the model knows it by once registered.
    pub(super) name: &'static str,
    /// The name and where they are from.
    pub label: &'static str,
    /// The catalog's id, which names its file.
    pub(super) id: &'static str,
    pub(super) sha256: &'static str,
}

const fn v(
    name: &'static str,
    label: &'static str,
    id: &'static str,
    sha256: &'static str,
) -> Voice {
    Voice {
        name,
        label,
        id,
        sha256,
    }
}

/// In the catalog's order: American, then British. Its storytelling
/// characters (a pirate, a dragon, ...) are left out.
pub const VOICES: &[Voice] = &[
    v(
        "Zoey",
        "Zoey (US)",
        "NbpkqMVS3CJeq2j8",
        "97c7f8c253413574406ab80dd23f49c3ebb2517163b00a9bf86b9c4cf43e7e23",
    ),
    v(
        "Juniper",
        "Juniper (US)",
        "NIWIOv5vTi5eRMj8",
        "444378eb06b7c492b86e8fc7d13e4db1a3c0cf3e68891a960bf6f0a41a13ef35",
    ),
    v(
        "Everly",
        "Everly (US)",
        "vjFyp2BcCyTlUmYb",
        "958ea94da14f46dd48c7f64adac11ed2ad2aa45f7ccd165dfebab5272664402e",
    ),
    v(
        "Harper",
        "Harper (US)",
        "4SZHfMpw-p46Ywgs",
        "6b3da6e2d796a20c51af892c482bd6509fb88267a221aff83c870843dee2a123",
    ),
    v(
        "Hadley",
        "Hadley (US)",
        "bXwrkHhURL1VFJdG",
        "a879938aa9a2df0a8220bdadef88137929f71e887bd91e7db205bd5fa11661d2",
    ),
    v(
        "Delia",
        "Delia (US)",
        "nGzMHMPAWGaJFHOo",
        "a0c3dcb91b2247eca56536be9ae8e8becc1c807b1136c5fe101552d6a155b24a",
    ),
    v(
        "Easton",
        "Easton (US)",
        "LMDIYE0Oa377Qh6Z",
        "45c582673cb20edb04ddcca2b5a8865ddfb0a82599efadb269021e87d20fbdd4",
    ),
    v(
        "Micah",
        "Micah (US)",
        "40QrMVgAxFiUnP9f",
        "0de1098d1051686a138d068e83ff09deb5053328bc74ec9541a1fdb90bfc24da",
    ),
    v(
        "Trevor",
        "Trevor (US)",
        "0zLApsZfVLLNaEGl",
        "dc1341c8937af5534e6bbcc5c0fc5e7c10312229b59061228074f93683fe2261",
    ),
    v(
        "Russell",
        "Russell (US)",
        "_6Aslh2DxfmnRLmP",
        "beae9e4030efce0a935fcb0f807dc0784d598bcaa87ad4aacb047436b1eaa411",
    ),
    v(
        "Preston",
        "Preston (US)",
        "qIxlZ7Ei8KvWlyQH",
        "6e04b84d3ae8751b22bca0a4f63936f9cb648f4f2182b2d0788071ea1c0b68a1",
    ),
    v(
        "Miles",
        "Miles (US)",
        "d9XCyhjo4JhkHF1d",
        "eab20e4f159b48cfbc01b1885804e24f681f80e7a64f909182763a4e3361bee8",
    ),
    v(
        "Maeve",
        "Maeve (UK)",
        "6PWnV0Nq4wu7RVBT",
        "56494ee67d533ad227ff0dfd0b1c13ff5aa91f1ad6e596e66c2986ba3005e844",
    ),
    v(
        "Freya",
        "Freya (UK)",
        "GgfEkEJtxZR7gnpy",
        "eb3cd47418349e618408c16bea7153988b3ad04b41a6033039dd474a9a4dcd23",
    ),
    v(
        "Pippa",
        "Pippa (UK)",
        "uem82D50GRv2Dwma",
        "d41a8f01d6e33450f1ce062d332914da10beee99e585dab531750706f187c48a",
    ),
    v(
        "Elodie-Rose",
        "Elodie-Rose (UK)",
        "y9bQqIDnyxwqK01t",
        "21eade9d83b2e66b9364e1b6cd999a3a6704c000a71f27f34e05ace5cdfd58bb",
    ),
    v(
        "Imogen",
        "Imogen (UK)",
        "gDT1nz7Ie36ZhL-C",
        "1980ab3c35fa98a25b5f3b5e643fd852e14ca8a12a4a26b06aaf1abf2a8c68b1",
    ),
    v(
        "Lottie",
        "Lottie (UK)",
        "m9MxpY6IUGXtWp76",
        "a906ebf17e43fded12b3d6bd077abb2df33bc86eff51c1beeb82e5d416527db3",
    ),
    v(
        "Alfie",
        "Alfie (UK)",
        "X6NceqF285Gr04gb",
        "4de75497fff3030168e8aa6dca23ffeb332b1bc8c25d0bf3507ceadac953ae9c",
    ),
    v(
        "Hugh",
        "Hugh (UK)",
        "YyKcxPG7iIgS3jsK",
        "3169d74b47a54d1eb15e4c243f56393abe9fe90c7e1c308ecf96ee67618b152a",
    ),
    v(
        "Edwin",
        "Edwin (UK)",
        "zUCxzrOrugTSis03",
        "ff1d0735b8b45710462b1d1f846da040f970c6eb62c7c2f36dbfb8e5bde74f1e",
    ),
    v(
        "Spencer",
        "Spencer (UK)",
        "JOW0vchyswkQUMDS",
        "cc9ac1107b0ffce282374a19beb7bfa95847724e6b7afbac991b4ae4277d5e6d",
    ),
    v(
        "Toby",
        "Toby (UK)",
        "dME3IWyZBvmh1n1q",
        "09ab315c7f4b72b4d71e66cb756184cedfb1f14d222d096e115bf95bfe7b29dc",
    ),
    v(
        "Teddy",
        "Teddy (UK)",
        "Zn7g6NxLqXlJb7Qi",
        "baea0ea9506f3237a5ebfc61afb7c72dbd189c5603b199ef42fbb00dbda379e0",
    ),
    v(
        "Bryony",
        "Bryony (UK)",
        "gfP44RlHwr2kEwk7",
        "bcc207a73b7885e45b49ab633d3377a10158292e3a7cef9cd6764ad107f1cb9b",
    ),
];
