use regex::RegexSet;

/// Types of alerts PipeBeam can raise.
#[derive(Debug, Clone)]
pub enum AlertType {
    /// A configured regex pattern matched a line of output.
    PatternMatch { pattern: String, line: String },
    /// The child process exited with a non-zero exit code.
    NonZeroExit { code: i32 },
}

/// Checks output lines against configured alert patterns and monitors exit codes.
pub struct AlertChecker {
    regex_set: Option<RegexSet>,
    patterns: Vec<String>,
    alert_on_exit: bool,
}

impl AlertChecker {
    /// Create a new AlertChecker with the given patterns and exit-code alerting flag.
    ///
    /// Invalid regex patterns are silently skipped with a warning logged.
    pub fn new(patterns: Vec<String>, alert_on_exit: bool) -> Self {
        let regex_set = if patterns.is_empty() {
            None
        } else {
            match RegexSet::new(&patterns) {
                Ok(set) => Some(set),
                Err(e) => {
                    tracing::warn!("Failed to compile alert patterns: {}. Alerts disabled.", e);
                    None
                }
            }
        };

        AlertChecker {
            regex_set,
            patterns,
            alert_on_exit,
        }
    }

    /// Check a single line of output against all configured patterns.
    /// Returns `Some(AlertType::PatternMatch)` if any pattern matches.
    pub fn check_line(&self, line: &str) -> Option<AlertType> {
        if let Some(ref set) = self.regex_set {
            let matches: Vec<_> = set.matches(line).into_iter().collect();
            if let Some(&idx) = matches.first() {
                return Some(AlertType::PatternMatch {
                    pattern: self.patterns[idx].clone(),
                    line: line.to_string(),
                });
            }
        }
        None
    }

    /// Check whether the process exit code should trigger an alert.
    /// Returns `Some(AlertType::NonZeroExit)` if the code is non-zero and alerting is enabled.
    pub fn check_exit(&self, code: i32) -> Option<AlertType> {
        if self.alert_on_exit && code != 0 {
            Some(AlertType::NonZeroExit { code })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_patterns() {
        let checker = AlertChecker::new(vec![], false);
        assert!(checker.check_line("ERROR something").is_none());
    }

    #[test]
    fn test_pattern_match() {
        let checker = AlertChecker::new(vec!["ERROR".to_string(), "FATAL".to_string()], false);
        let result = checker.check_line("2024-01-01 ERROR: disk full");
        assert!(result.is_some());
        match result.unwrap() {
            AlertType::PatternMatch { pattern, line } => {
                assert_eq!(pattern, "ERROR");
                assert!(line.contains("disk full"));
            }
            _ => panic!("Expected PatternMatch"),
        }
    }

    #[test]
    fn test_no_match() {
        let checker = AlertChecker::new(vec!["ERROR".to_string()], false);
        assert!(checker.check_line("all good here").is_none());
    }

    #[test]
    fn test_exit_code_alert() {
        let checker = AlertChecker::new(vec![], true);
        assert!(checker.check_exit(1).is_some());
        assert!(checker.check_exit(0).is_none());
    }

    #[test]
    fn test_exit_code_disabled() {
        let checker = AlertChecker::new(vec![], false);
        assert!(checker.check_exit(1).is_none());
    }

    #[test]
    fn test_multiple_patterns() {
        let checker = AlertChecker::new(
            vec!["ERROR".to_string(), "WARN".to_string(), "panic".to_string()],
            false,
        );
        assert!(checker.check_line("thread 'main' panic at line 42").is_some());
        assert!(checker.check_line("WARN: low memory").is_some());
        assert!(checker.check_line("INFO: started").is_none());
    }
}
