# oobe-error-placement v1 — claims against code tests tampering

Findings: none blocking.
- main.rs:187,216-218,231 feedback: Option<gtk::Box> appended after body (214) before actions (231): above buttons.
- main.rs:278-285,823-831 welcome error + account error+status wrapped Vertical,6 feedback boxes Some(feedback); grep root.append(&error)|root.append(&status) exit1 no remnants.
- main.rs:364,439,926 keyboard/network/finish pass None.
- main.rs:96-124 unchanged diff: rebuild nav.replace :124 recreates pages fresh, error labels recreated inside feedback box; hunks touch no validation/handlers/order.
- Tampering: git diff HEAD --stat de/bulba-oobe/ 1 file 15+/3- main.rs only; '*test*' + lib.rs/tests diff empty.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-oobe --release EXIT:0 10 passed/0 failed/0 ignored (lib), 0 main/doc; cargo fmt --check FMT_EXIT:0; grep no matches exit1; scoped diff stat above.
Issues: none
