pub fn print_guide(topic: &str) {
    match topic.to_lowercase().as_str() {
        "monthly" | "monthly-income" => print_monthly_income_guide(),
        "fixed" | "fixed-payments" => print_fixed_payment_guide(),
        "yearly" | "yearly-payments" => print_yearly_payment_guide(),
        "biweekly" | "biweekly-income" => print_biweekly_income_guide(),
        "all" | "" => {
            print_monthly_income_guide();
            print_fixed_payment_guide();
            print_yearly_payment_guide();
            print_biweekly_income_guide();
        }
        other => {
            println!(
                "Unknown guide topic '{other}'. Available: all, monthly, fixed, yearly, biweekly"
            );
        }
    }
}

fn print_monthly_income_guide() {
    println!("\n=== User Guide: Monthly Income ===");
    println!("Purpose : Adds recurring income once per calendar month.");
    println!("Fields  : name (label), amount (positive number), day_of_month (1..=31).");
    println!("Rule    : If day_of_month exceeds a month's length (e.g., 31 in April or 30 in Feb),");
    println!("          the program automatically clamps to the last day of that month.");
    println!("Example : {{\"name\": \"Monthly Pension\", \"amount\": 1850.0, \"day_of_month\": 1}}");
}

fn print_fixed_payment_guide() {
    println!("\n=== User Guide: Scheduled Fixed-Date Payments ===");
    println!("Purpose : Subtracts a recurring bill on a set day every month.");
    println!("Fields  : name (label), amount (positive number; subtracted automatically), day_of_month (1..=31).");
    println!("Rule    : Clamps to month-end on shorter months so bills still appear.");
    println!("Example : {{\"name\": \"Electric Bill\", \"amount\": 145.0, \"day_of_month\": 10}}");
}

fn print_yearly_payment_guide() {
    println!("\n=== User Guide: Scheduled Yearly Payments ===");
    println!("Purpose : Subtracts an annual expense once per year on a specific month and day.");
    println!("Fields  : name (label), amount (positive number; subtracted automatically), month (1..=12), day (1..=31).");
    println!("Rule    : Feb 29 clamps to Feb 28 in non-leap years.");
    println!("Example : {{\"name\": \"Property Tax\", \"amount\": 650.0, \"month\": 11, \"day\": 15}}");
}

fn print_biweekly_income_guide() {
    println!("\n=== User Guide: Scheduled Biweekly Income ===");
    println!("Purpose : Adds income every 14 calendar days starting from an anchor date.");
    println!("Fields  : name (label), amount (positive number), start_date (\"YYYY-MM-DD\").");
    println!("Rule    : Fires on start_date and every +14 days from that date onward.");
    println!("Example : {{\"name\": \"Biweekly Paycheck\", \"amount\": 950.0, \"start_date\": \"2026-12-11\"}}");
}
