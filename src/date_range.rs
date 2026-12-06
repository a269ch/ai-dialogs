use chrono::{DateTime, NaiveDate, NaiveDateTime};

use crate::error::{AppError, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateRange {
    start: NaiveDate,
    end: NaiveDate,
}

impl DateRange {
    pub fn parse(input: &str) -> Result<Self> {
        let input = input.trim();
        let (start, end) = input.split_once("..").unwrap_or((input, input));
        let start = parse_date(start)?;
        let end = parse_date(end)?;
        if start > end {
            return Err(AppError::General(
                "Start date must not be after end date".into(),
            ));
        }
        Ok(Self { start, end })
    }

    pub fn label(&self) -> String {
        if self.start == self.end {
            self.start.to_string()
        } else {
            format!("{}..{}", self.start, self.end)
        }
    }

    pub fn includes(&self, timestamp: Option<&str>) -> Option<bool> {
        let value = timestamp?;
        let date = DateTime::parse_from_rfc3339(value)
            .map(|dt| dt.date_naive())
            .ok()
            .or_else(|| {
                ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"]
                    .iter()
                    .find_map(|format| {
                        NaiveDateTime::parse_from_str(value, format)
                            .ok()
                            .map(|dt| dt.date())
                    })
            })
            .or_else(|| parse_date(value).ok())?;
        Some(date >= self.start && date <= self.end)
    }

    pub fn ensure_nonempty(&self, selected: usize, undated: usize) -> Result<()> {
        if selected == 0 {
            Err(AppError::General(format!(
                "No messages in date range {} ({undated} missing/invalid timestamps); no file created",
                self.label()
            )))
        } else {
            Ok(())
        }
    }
}

fn parse_date(value: &str) -> Result<NaiveDate> {
    if value.len() == 10
        && value.as_bytes()[4] == b'-'
        && value.as_bytes()[7] == b'-'
        && let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d")
    {
        return Ok(date);
    }
    Err(AppError::General(format!(
        "Invalid date '{value}': expected YYYY-MM-DD or YYYY-MM-DD..YYYY-MM-DD"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_includes_both_days_in_recorded_timezone() {
        let range = DateRange::parse("2026-09-12..2026-09-14").unwrap();
        for (timestamp, expected) in [
            ("2026-09-11T23:59:59Z", Some(false)),
            ("2026-09-12T00:00:00+14:00", Some(true)),
            ("2026-09-14T23:59:59.999-12:00", Some(true)),
            ("2026-09-15T00:00:00-05:00", Some(false)),
            ("2026-09-14 12:00:00", Some(true)),
            ("2026-09-14", Some(true)),
            ("2026-09-14-garbage", None),
            ("01:48:41", None),
            ("", None),
        ] {
            assert_eq!(range.includes(Some(timestamp)), expected, "{timestamp}");
        }
        assert_eq!(range.includes(None), None);
    }

    #[test]
    fn invalid_and_reversed_ranges_are_rejected() {
        for input in [
            "",
            "2026-02-29",
            "2026-9-14",
            "2026-09-15..2026-09-14",
            "2026-09-14..",
            "..2026-09-14",
        ] {
            assert!(DateRange::parse(input).is_err(), "{input}");
        }
        assert_eq!(
            DateRange::parse("2024-02-29").unwrap().label(),
            "2024-02-29"
        );
    }
}
