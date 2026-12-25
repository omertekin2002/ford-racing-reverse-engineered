//! Module numbers and the way a module ends.

/// The screens (0x4a5d50, names at 0x59192c). The numbers are the original's; `ui-engine.md` 4.2 has the file of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Module {
    CarSelect = 1,
    ChallengeSelect = 2,
    CollectionMode = 3,
    CollectionStatus = 4,
    CompetitionCarSelect = 5,
    CompetitionDescription = 6,
    CompetitionSelect = 7,
    DriverDetails = 8,
    DriverNameEntry = 9,
    DriverRating = 10,
    DriverRecords = 11,
    DriverSelect = 12,
    DriverSettings = 13,
    DriverStats = 14,
    FileAutosave = 15,
    FileLoad = 16,
    FileLoadAtBootup = 17,
    FileSave = 18,
    GameFlow = 19,
    GameFlowMultiplayer = 20,
    HighScoreNameEntry = 21,
    HighScoreTable = 22,
    Instructions = 23,
    Language = 24,
    LoadingAttractMode = 25,
    LoadingRace = 26,
    MultiplayerMode = 27,
    NetAlterSettings = 28,
    NetCarSelect = 29,
    NetCreate = 30,
    NetGames = 31,
    NetLobby = 32,
    NetMenu = 33,
    NetQuickMatch = 34,
    NetSearch = 35,
    NetPositions = 36,
    NetQuickSearch = 37,
    NetOptiSearchSettings = 38,
    NetOptiSearch = 39,
    NetOptiMatchList = 40,
    NetConnectingToServer = 41,
    Options = 42,
    OptionsAudio = 43,
    OptionsControlsButtonConfig = 44,
    OptionsControlsCalibration = 45,
    OptionsControlsPlayer = 46,
    OptionsControlsSteeringWheel = 47,
    OptionsControlsType = 48,
    OptionsCredits = 49,
    OptionsDisplay = 50,
    OptionsGame = 51,
    PauseInstructions = 52,
    PauseOptionsPlayer1 = 53,
    PauseOptionsPlayer2 = 54,
    RaceEnd = 56,
    RaceOptions = 57,
    RaceResults = 58,
    Rewards = 59,
    ScreenFrequency = 60,
    SingleplayerMode = 61,
    Start = 62,
    TrackSelect = 63,
    TrophyCollection = 64,
    RoundIntro = 66,
    CompetitionIntro = 67,
    RoundResults = 68,
    CompetitionStatus = 69,
    CompetitionResults = 70,
    EndOfRound = 71,
    EndOfCompetitionSequence = 72,
    EndOfAllCompetitions = 73,
    DriverpHighScores = 74,
    EnterGameServer = 75,
}

impl Module {
    /// 0x49b7dd: ESC does nothing but the LOCKED sound in the others (0x5918d8).
    pub fn allows_back(self) -> bool {
        !matches!(
            self,
            Self::Language
                | Self::ScreenFrequency
                | Self::Start
                | Self::DriverSelect
                | Self::RaceResults
                | Self::Rewards
                | Self::DriverNameEntry
                | Self::HighScoreNameEntry
                | Self::HighScoreTable
                | Self::RoundIntro
                | Self::CompetitionIntro
                | Self::RoundResults
                | Self::CompetitionStatus
                | Self::CompetitionResults
                | Self::EndOfRound
                | Self::EndOfCompetitionSequence
                | Self::EndOfAllCompetitions
                | Self::DriverRating
                | Self::RaceEnd
        )
    }
}

/// A value that a closed module leaves for the gameflow (gameflow +0x98, 0x50 bytes: type, number or text).
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    /// The original's value type (0x49cbb0); each screen's section of the specs lists the ones it returns.
    pub kind: i32,
    /// Whole number.
    pub number: i32,
    /// Fraction.
    pub real: f32,
    /// Text.
    pub text: String,
}

impl Value {
    /// A whole number of a kind.
    pub fn number(kind: i32, number: i32) -> Self {
        Self {
            kind,
            number,
            real: 0.0,
            text: String::new(),
        }
    }
}

/// State of the open module after a pass.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Still open.
    Open,
    /// Ended with DONE (2) and its values.
    Done(Vec<Value>),
    /// Ended with BACK (1).
    Back,
    /// 0x49a7d0: EXIT TO OS was confirmed. The program ends without saving.
    Quit,
}
