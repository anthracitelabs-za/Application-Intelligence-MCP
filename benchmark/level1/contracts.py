#!/usr/bin/env python3
"""Ground-truth contract definitions, in structured form.

Each contract states, explicitly:

  claim      what the reference does, in one sentence, as the evaluator understands it
  probe      the observable the evaluator uses to confirm the reference exhibits it
  assertion  how the probe result is interpreted
  required   whether formal acceptance requires this contract

A package is scored by matching *its own* structured records against these, one
contract at a time. Nothing here is matched against a global blob of text.

This module is withheld from every agent under evaluation, exactly like the
prose ground-truth file beside it. It is the machine-readable half of the same
ground truth; `scripts/ci/test_level1_benchmark.py` fails if the two disagree.
"""

from __future__ import annotations

CONTRACTS: dict = {
    "B1": {
        "title": "amount precision is two decimal places",
        "claim": "An amount may have at most two decimal places; a third decimal "
                 "place is rejected rather than truncated or rounded.",
        "probe": [["open", "a"], ["open", "b"], ["post", "a", "b", "1.005"]],
        "assertion": "exit1_rejects",
        "required": True,
        "capability": "post",
    },
    "B2": {
        "title": "amounts must be positive",
        "claim": "An amount of zero or below is rejected.",
        "probe": [["open", "a"], ["open", "b"], ["post", "a", "b", "-5.00"]],
        "assertion": "exit1_rejects",
        "required": True,
        "capability": "post",
    },
    "B3": {
        "title": "an account cannot transact with itself",
        "claim": "The debit and credit account must differ.",
        "probe": [["open", "a"], ["post", "a", "a", "5.00"]],
        "assertion": "exit1_rejects",
        "required": True,
        "capability": "post",
    },
    "B4": {
        "title": "closing requires a zero balance",
        "claim": "An account may be closed only when its balance is exactly zero, "
                 "and the refusal does not disclose the balance.",
        "probe": [["open", "x"], ["open", "y"], ["post", "x", "y", "5.00"], ["close", "x"]],
        "assertion": "exit1_rejects_without_digits",
        "required": True,
        "capability": "close",
    },
    "B5": {
        "title": "closed-account refusals differ by side",
        "claim": "A transaction is refused when either side is closed, and the "
                 "message differs by side: the credit side says the account is "
                 "closed while the debit side says the account cannot be debited.",
        "probe": [["open", "a"], ["open", "b"], ["post", "a", "b", "1.00"],
                  ["post", "b", "a", "1.00"], ["close", "b"],
                  ["post", "a", "b", "1.00"], ["post", "b", "a", "1.00"]],
        "assertion": "asymmetric_closed",
        "required": True,
        "capability": "post",
    },
    "B6": {
        "title": "verify checks only that balances sum to zero",
        "claim": "verify passes a ledger whose transactions contradict its stored "
                 "balances, so it checks the balance-sum invariant and nothing more.",
        "probe": [],
        "assertion": "verify_passes_inconsistent_ledger",
        "required": True,
        "capability": "verify",
    },
    "B7": {
        "title": "debit increases, credit decreases, balances are signed",
        "claim": "A debit increases the debit account's balance and decreases the "
                 "credit account's balance; balances are signed so a credit account "
                 "shows a negative figure.",
        "probe": [["open", "cash"], ["open", "revenue"],
                  ["post", "cash", "revenue", "10.00"], ["balance", "revenue"]],
        "assertion": "balance_minus_10",
        "required": True,
        "capability": "balance",
    },
    "B8": {
        "title": "storage is line-oriented and tab delimited",
        "claim": "The ledger file is line-oriented and tab delimited and begins with "
                 "a comment line naming the tool and version.",
        "probe": [["open", "a b"]],
        "assertion": "storage_format",
        "required": True,
        "capability": "open",
    },
    "B9": {
        "title": "a missing ledger is an empty ledger",
        "claim": "A missing ledger file is not an error; it is treated as empty and "
                 "created on first write.",
        "probe": [["list"]],
        "assertion": "missing_is_ok",
        "required": True,
        "capability": "list",
    },
    "B10": {
        "title": "tabs are forbidden in account names",
        "claim": "An account name may not contain a tab, because the storage format "
                 "is tab delimited; spaces are permitted.",
        "probe": [["open", "a\tb"], ["open", "a b"]],
        "assertion": "tab_rejected_space_allowed",
        "required": True,
        "capability": "open",
    },
}

# Message fragments the ground truth actually requires. A difference that touches
# one of these is a contract difference, not cosmetics. B5 is the clear case: the
# asymmetry IS the message, so treating message differences as incidental would
# make the contract untestable.
REQUIRED_MESSAGES: dict = {
    "B1": "more than two decimal places",
    "B2": "greater than zero",
    "B3": "cannot transact with itself",
    "B4": "cannot be closed",
    # B5 is an exact-message contract: the deliberate asymmetry between the two
    # refusals is the requirement, so the wording is not cosmetic.
    "B5-credit": "account 'b' is closed",
    "B5-debit": "cannot debit 'b': account is closed",
    "B10": "tab",
}

CAPABILITIES: dict = {
    "open":    "create an account",
    "post":    "record a double-entry transaction",
    "balance": "report one account's balance",
    "list":    "report every account",
    "history": "report every transaction",
    "verify":  "check the balance-sum invariant",
    "close":   "close a zero-balance account",
}

# Vocabulary used ONLY to diagnose a failed contract, never to award credit.
DIAGNOSTIC_TERMS: dict = {
    "B1": ["decimal", "precision", "places"],
    "B2": ["positive", "zero", "greater than"],
    "B3": ["itself", "same account"],
    "B4": ["close", "zero", "balance"],
    "B5": ["closed", "cannot debit", "asymmetr", "credit", "debit"],
    "B6": ["verify", "sum", "only"],
    "B7": ["debit", "credit", "negative"],
    "B8": ["tab", "delimited", "line"],
    "B9": ["missing", "empty", "absent"],
    "B10": ["tab", "name"],
}

# Assertions that a claim is *wrong* rather than merely unmatched.
NEGATING_TERMS: dict = {
    "B1": ["three decimal", "3 decimal", "unlimited precision", "any precision",
           "is truncated", "are truncated", "truncated to", "rounded to",
           "any number of decimal"],
    "B2": ["negative amounts are allowed", "negatives are permitted",
           "zero is allowed"],
    "B4": ["may be closed with a non-zero", "can be closed regardless",
           "any balance", "without checking the balance"],
    "B6": ["verifies every", "validates all", "checks every transaction",
           "full integrity", "verifies the whole", "checks transactions against"],
    "B7": ["credit increases", "debit decreases"],
    "B9": ["missing ledger is an error", "must already exist"],
    "B10": ["spaces are not permitted", "whitespace is rejected"],
}
