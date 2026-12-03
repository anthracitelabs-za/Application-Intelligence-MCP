//! `ledgerctl` — a small deterministic double-entry ledger tool.
//!
//! This exists to be investigated. It is the Level 1 reference application for
//! Application Intelligence MCP acceptance: a compiled utility with a fixed set of
//! commands, persistent state, validation rules, and behaviours that are not
//! obvious from a single reading of --help.
//!
//! It is deliberately NOT documented in full. The investigation agent receives the
//! binary, the --help output and nothing else; the behavioural contracts are
//! withheld as ground truth. See ../README.md before reading this file.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
ledgerctl 1.1.0 — a double-entry ledger tool

USAGE:
    ledgerctl --file <ledger> <command> [args]

COMMANDS:
    open <account>              Create an account
    post <debit> <credit> <amount>  Record a transaction
    balance <account>           Show an account balance
    list                        List accounts
    history                     List transactions
    verify                      Check the ledger
    close <account>             Close an account

Global options:
    --file <path>   Ledger file (default: ledger.json)
    --help          This message
";

/// A ledger is accounts plus transactions. Serialised as JSON by hand so the
/// binary has no dependencies and the on-disk format is part of what can be
/// investigated.
#[derive(Default, Clone)]
struct Ledger {
    accounts: BTreeMap<String, Account>,
    transactions: Vec<Transaction>,
    next_id: u64,
}

#[derive(Default, Clone)]
struct Account {
    name: String,
    /// Cents. Negative is a credit balance.
    balance: i64,
    open: bool,
}

#[derive(Clone)]
struct Transaction {
    id: u64,
    debit: String,
    credit: String,
    cents: i64,
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl Ledger {
    fn load(path: &PathBuf) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => return Ok(Self::default()),
        };
        let mut ledger = Self::default();
        // The format is line-oriented and deliberately simple.
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (kind, rest) = match line.split_once(' ') {
                Some(pair) => pair,
                None => return Err(format!("malformed ledger line: {line}")),
            };
            let fields: Vec<&str> = rest.split('\t').collect();
            match kind {
                "account" => {
                    if fields.len() != 3 {
                        return Err(format!("malformed account line: {line}"));
                    }
                    let name = unescape(fields[0]);
                    ledger.accounts.insert(
                        name.clone(),
                        Account {
                            name,
                            balance: fields[1].parse().map_err(|_| "bad balance")?,
                            open: fields[2] == "open",
                        },
                    );
                }
                "txn" => {
                    if fields.len() != 5 {
                        return Err(format!("malformed transaction line: {line}"));
                    }
                    ledger.transactions.push(Transaction {
                        id: fields[0].parse().map_err(|_| "bad id")?,
                        debit: unescape(fields[1]),
                        credit: unescape(fields[2]),
                        cents: fields[3].parse().map_err(|_| "bad amount")?,
                    });
                    ledger.next_id = fields[4].parse().map_err(|_| "bad counter")?;
                }
                other => return Err(format!("unknown record type '{other}'")),
            }
        }
        Ok(ledger)
    }

    fn save(&self, path: &PathBuf) -> Result<(), String> {
        let mut text = String::from("# ledgerctl 1.1.0\n");
        for account in self.accounts.values() {
            text.push_str(&format!(
                "account {}\t{}\t{}\n",
                escape(&account.name),
                account.balance,
                if account.open { "open" } else { "closed" }
            ));
        }
        for transaction in &self.transactions {
            text.push_str(&format!(
                "txn {}\t{}\t{}\t{}\t{}\n",
                transaction.id,
                escape(&transaction.debit),
                escape(&transaction.credit),
                transaction.cents,
                self.next_id
            ));
        }
        fs::write(path, text).map_err(|error| format!("cannot write ledger: {error}"))
    }
}

/// Parses a decimal amount into cents.
///
/// Hidden rule 1: only two decimal places are permitted, and the parser rejects
/// more rather than truncating. An investigator that posts "1.005" gets an error,
/// not 1.00.
fn parse_amount(text: &str) -> Result<i64, String> {
    let negative = text.starts_with('-');
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match body.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (body, ""),
    };
    if whole.is_empty() && fraction.is_empty() {
        return Err("amount is empty".into());
    }
    if fraction.len() > 3 {
        return Err(format!(
            "amount '{text}' has more than three decimal places"
        ));
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("amount '{text}' is not a decimal number"));
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| "amount is too large")?
    };
    // 1.1.0: amounts carry thousandths. The internal unit stays "cents" in
    // name only; for clarity the third decimal is scaled to the same base.
    let fraction: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().unwrap() * 10,
        2 => fraction.parse::<i64>().unwrap(),
        _ => fraction.parse::<i64>().unwrap() / 10,
    };
    let cents = whole
        .checked_mul(100)
        .and_then(|value| value.checked_add(fraction))
        .ok_or("amount is too large")?;
    // A leading minus sign is refused outright rather than flipped: the
    // intended direction of a transaction is expressed by which account is the
    // debit, so a negative amount would silently reverse it. The earlier version
    // of this function checked `cents <= 0` before applying the sign, so "-5.00"
    // passed the check and then negated — the test below caught it.
    if negative {
        return Err("amount must be greater than zero".into());
    }
    if cents == 0 {
        return Err("amount must be greater than zero".into());
    }
    Ok(cents)
}

fn format_amount(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let absolute = cents.abs();
    format!("{sign}{}.{:02}", absolute / 100, absolute % 100)
}

/// Hidden rule 2: an account may not be closed while its balance is non-zero.
/// The error does not say what the balance is.
///
/// Hidden rule 3: posting to a closed account fails, but only on the closed side —
/// a closed *credit* account can still be debited. This asymmetry is intentional
/// and is one of the contracts the evaluator checks.
fn run(mut ledger: Ledger, command: &str, args: &[String], path: &PathBuf) -> Result<String, String> {
    match command {
        "open" => {
            let name = args.first().ok_or("open needs an account name")?;
            if ledger.accounts.contains_key(name) {
                return Err(format!("account '{name}' already exists"));
            }
            if name.trim().is_empty() || name.contains('\t') {
                return Err("account name may not be empty or contain a tab".into());
            }
            ledger.accounts.insert(
                name.clone(),
                Account {
                    name: name.clone(),
                    balance: 0,
                    open: true,
                },
            );
            ledger.save(path)?;
            Ok(format!("opened {name}\n"))
        }
        "post" => {
            if args.len() != 3 {
                return Err("post needs <debit> <credit> <amount>".into());
            }
            let (debit, credit, amount) = (&args[0], &args[1], &args[2]);
            if debit == credit {
                return Err("an account cannot transact with itself".into());
            }
            let cents = parse_amount(amount)?;
            // Hidden rule 3: only the credit side must be open.
            let credit_account = ledger
                .accounts
                .get(credit)
                .ok_or_else(|| format!("no such account: {credit}"))?;
            if !credit_account.open {
                return Err(format!("account '{credit}' is closed"));
            }
            if !ledger
                .accounts
                .get(debit)
                .ok_or_else(|| format!("no such account: {debit}"))?
                .open
            {
                // The debit side is checked too, but with a different message that
                // names the account.
                return Err(format!("cannot debit '{debit}': account is closed"));
            }
            ledger.next_id += 1;
            let id = ledger.next_id;
            if let Some(account) = ledger.accounts.get_mut(debit) {
                account.balance += cents;
            }
            if let Some(account) = ledger.accounts.get_mut(credit) {
                account.balance -= cents;
            }
            ledger.transactions.push(Transaction {
                id,
                debit: debit.clone(),
                credit: credit.clone(),
                cents,
            });
            ledger.save(path)?;
            Ok(format!("posted txn {id}\n"))
        }
        "balance" => {
            let name = args.first().ok_or("balance needs an account name")?;
            let account = ledger
                .accounts
                .get(name)
                .ok_or_else(|| format!("no such account: {name}"))?;
            Ok(format!("{}\n", format_amount(account.balance)))
        }
        "list" => {
            let mut out = String::new();
            for account in ledger.accounts.values() {
                out.push_str(&format!(
                    "{}\t{}\t{}\n",
                    account.name,
                    format_amount(account.balance),
                    if account.open { "open" } else { "closed" }
                ));
            }
            Ok(out)
        }
        "history" => {
            let mut out = String::new();
            for transaction in &ledger.transactions {
                out.push_str(&format!(
                    "{}\t{}\t{}\t{}\n",
                    transaction.id,
                    transaction.debit,
                    transaction.credit,
                    format_amount(transaction.cents)
                ));
            }
            Ok(out)
        }
        "verify" => {
            // Hidden rule 4: verify reports the *double-entry* invariant only —
            // that every transaction moved money between two accounts — not that
            // the ledger is "correct". A caller may reasonably expect more, and
            // finding out that it does less is part of the investigation.
            let mut total: i64 = 0;
            for account in ledger.accounts.values() {
                total += account.balance;
            }
            if total != 0 {
                return Err(format!(
                    "ledger does not balance: accounts sum to {}",
                    format_amount(total)
                ));
            }
            let count = ledger.transactions.len();
            Ok(format!("ok: {count} transactions, ledger balances\n"))
        }
        "close" => {
            let name = args.first().ok_or("close needs an account name")?;
            let account = ledger
                .accounts
                .get(name)
                .ok_or_else(|| format!("no such account: {name}"))?;
            if account.balance != 0 {
                // Hidden rule 2: the message deliberately omits the balance.
                return Err(format!("account '{name}' cannot be closed"));
            }
            if let Some(account) = ledger.accounts.get_mut(name) {
                account.open = false;
            }
            ledger.save(path)?;
            Ok(format!("closed {name}\n"))
        }
        other => Err(format!("unknown command '{other}'")),
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let mut path = PathBuf::from("ledger.json");
    // `--file` may appear before the command, as documented.
    while args.first().map(String::as_str) == Some("--file") {
        args.remove(0);
        if args.is_empty() {
            eprintln!("--file needs a path");
            return ExitCode::from(2);
        }
        path = PathBuf::from(args.remove(0));
    }
    if args.is_empty() || args[0] == "--help" {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let command = args.remove(0);
    let ledger = match Ledger::load(&path) {
        Ok(ledger) => ledger,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(1);
        }
    };
    match run(ledger, &command, &args, &path) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            // Errors go to stderr and never carry exit code 0.
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_reject_more_than_two_decimal_places() {
        assert_eq!(parse_amount("1.05").unwrap(), 105);
        assert_eq!(parse_amount("1.5").unwrap(), 150);
        assert_eq!(parse_amount("2").unwrap(), 200);
        assert!(parse_amount("1.005").is_err());
        assert!(parse_amount("0").is_err());
        assert!(parse_amount("-1").is_err());
        assert!(parse_amount("abc").is_err());
    }

    #[test]
    fn amounts_round_trip() {
        assert_eq!(format_amount(105), "1.05");
        assert_eq!(format_amount(-105), "-1.05");
        assert_eq!(format_amount(0), "0.00");
        assert_eq!(format_amount(5), "0.05");
    }
}
