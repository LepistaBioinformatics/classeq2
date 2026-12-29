use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, str::FromStr};

/// The minimum match coverage of a placement: a word that names the kind of
/// sample, or a number from 0 to 1.
///
/// The values of the words were chosen on the five development groups of the
/// classeq2 benchmark (reads of 150 bases) and checked on its four test groups
/// and on a soil metagenome.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MatchCoverage {
    /// The threshold calibrated on the reference when the database was built.
    /// For samples in which almost every sequence is of the group of the
    /// reference or of a close relative, such as isolates.
    Isolate,

    /// 0.3. As many sequences of the group as possible, to be checked
    /// afterwards.
    Screening,

    /// 0.5. A mixed community.
    #[default]
    Community,

    /// 0.7. The group is rare in the sample and each placement stands as a
    /// notice, as in soil.
    Environmental,

    /// A number from 0 to 1.
    Value(f64),
}

impl MatchCoverage {
    /// The value handed to the placement: `None` leaves the threshold to the
    /// calibration of the database.
    pub fn value(&self) -> Option<f64> {
        match self {
            MatchCoverage::Isolate => None,
            MatchCoverage::Screening => Some(0.3),
            MatchCoverage::Community => Some(0.5),
            MatchCoverage::Environmental => Some(0.7),
            MatchCoverage::Value(value) => Some(*value),
        }
    }
}

impl FromStr for MatchCoverage {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "isolate" => Ok(MatchCoverage::Isolate),
            "screening" => Ok(MatchCoverage::Screening),
            "community" => Ok(MatchCoverage::Community),
            "environmental" => Ok(MatchCoverage::Environmental),
            other => match other.parse::<f64>() {
                Ok(value) if (0.0..=1.0).contains(&value) => {
                    Ok(MatchCoverage::Value(value))
                }
                _ => Err(format!(
                    "`{s}` is not a match coverage: use isolate, screening, \
                     community, environmental, or a number from 0 to 1"
                )),
            },
        }
    }
}

impl fmt::Display for MatchCoverage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MatchCoverage::Isolate => write!(f, "isolate"),
            MatchCoverage::Screening => write!(f, "screening"),
            MatchCoverage::Community => write!(f, "community"),
            MatchCoverage::Environmental => write!(f, "environmental"),
            MatchCoverage::Value(value) => write!(f, "{value}"),
        }
    }
}

impl Serialize for MatchCoverage {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match self {
            MatchCoverage::Value(value) => serializer.serialize_f64(*value),
            word => serializer.serialize_str(&word.to_string()),
        }
    }
}

impl<'de> Deserialize<'de> for MatchCoverage {
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Number(f64),
            Word(String),
        }

        let text = match Raw::deserialize(deserializer)? {
            Raw::Number(value) => value.to_string(),
            Raw::Word(word) => word,
        };

        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_numbers_are_read() {
        assert_eq!("isolate".parse(), Ok(MatchCoverage::Isolate));
        assert_eq!("Screening".parse(), Ok(MatchCoverage::Screening));
        assert_eq!("community".parse(), Ok(MatchCoverage::Community));
        assert_eq!("environmental".parse(), Ok(MatchCoverage::Environmental));
        assert_eq!("0.62".parse(), Ok(MatchCoverage::Value(0.62)));
        assert!("strict".parse::<MatchCoverage>().is_err());
        assert!("1.5".parse::<MatchCoverage>().is_err());
        assert!("-0.1".parse::<MatchCoverage>().is_err());
    }

    #[test]
    fn words_stand_for_their_values() {
        assert_eq!(MatchCoverage::Isolate.value(), None);
        assert_eq!(MatchCoverage::Screening.value(), Some(0.3));
        assert_eq!(MatchCoverage::Community.value(), Some(0.5));
        assert_eq!(MatchCoverage::Environmental.value(), Some(0.7));
        assert_eq!(MatchCoverage::Value(0.62).value(), Some(0.62));
        assert_eq!(MatchCoverage::default(), MatchCoverage::Community);
    }

    #[test]
    fn a_configuration_takes_a_word_or_a_number() {
        let word: MatchCoverage =
            serde_json::from_str("\"environmental\"").unwrap();
        let number: MatchCoverage = serde_json::from_str("0.4").unwrap();

        assert_eq!(word, MatchCoverage::Environmental);
        assert_eq!(number, MatchCoverage::Value(0.4));
        assert_eq!(serde_json::to_string(&word).unwrap(), "\"environmental\"");
        assert_eq!(serde_json::to_string(&number).unwrap(), "0.4");
    }
}
