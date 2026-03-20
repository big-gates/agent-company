---
domain: finance
sub_domain: reporting
audience: [financial-analyst, auditor, finance-reviewer]
keywords: [pnl, balance-sheet, cash-flow, report-templates, financial-statements]
last-updated: 2026-03-20
---
# Standard Financial Report Templates

## 1. Profit & Loss Statement (Income Statement)

### Structure

```
Revenue
  Sales Revenue
  Service Revenue
  Other Revenue
- Cost of Goods Sold (COGS)
  Direct Materials
  Direct Labor
  Manufacturing Overhead
= Gross Profit

- Operating Expenses
  Selling, General & Administrative (SG&A)
    Salaries & Wages
    Rent & Occupancy
    Marketing & Advertising
    Depreciation & Amortization
    Utilities
    Insurance
    Professional Fees
    Other SG&A
  Research & Development (R&D)
= Operating Income (EBIT)

+/- Other Income / (Expense)
  Interest Income
  Interest Expense
  Gain / (Loss) on Investments
= Income Before Tax

- Income Tax Expense
= Net Income
```

### JSON Template

```json
{
  "statement": "profit_and_loss",
  "period": {
    "start": "YYYY-MM-DD",
    "end": "YYYY-MM-DD",
    "type": "monthly|quarterly|annual"
  },
  "currency": "USD",
  "sections": {
    "revenue": {
      "sales_revenue": 0.0,
      "service_revenue": 0.0,
      "other_revenue": 0.0,
      "total_revenue": 0.0
    },
    "cogs": {
      "direct_materials": 0.0,
      "direct_labor": 0.0,
      "manufacturing_overhead": 0.0,
      "total_cogs": 0.0
    },
    "gross_profit": 0.0,
    "operating_expenses": {
      "salaries_wages": 0.0,
      "rent_occupancy": 0.0,
      "marketing_advertising": 0.0,
      "depreciation_amortization": 0.0,
      "utilities": 0.0,
      "insurance": 0.0,
      "professional_fees": 0.0,
      "research_development": 0.0,
      "other_sga": 0.0,
      "total_operating_expenses": 0.0
    },
    "operating_income": 0.0,
    "other_income_expense": {
      "interest_income": 0.0,
      "interest_expense": 0.0,
      "investment_gains_losses": 0.0,
      "total_other": 0.0
    },
    "income_before_tax": 0.0,
    "income_tax_expense": 0.0,
    "net_income": 0.0
  }
}
```

## 2. Balance Sheet (Statement of Financial Position)

### Structure

```
ASSETS
  Current Assets
    Cash & Cash Equivalents
    Short-term Investments
    Accounts Receivable (net)
    Inventory
    Prepaid Expenses
    Other Current Assets
  Total Current Assets

  Non-Current Assets
    Property, Plant & Equipment (net)
    Intangible Assets (net)
    Long-term Investments
    Goodwill
    Other Non-Current Assets
  Total Non-Current Assets

TOTAL ASSETS

LIABILITIES
  Current Liabilities
    Accounts Payable
    Accrued Liabilities
    Short-term Debt
    Current Portion of Long-term Debt
    Deferred Revenue
    Other Current Liabilities
  Total Current Liabilities

  Non-Current Liabilities
    Long-term Debt
    Deferred Tax Liabilities
    Pension Obligations
    Other Non-Current Liabilities
  Total Non-Current Liabilities

TOTAL LIABILITIES

SHAREHOLDERS' EQUITY
  Common Stock
  Additional Paid-in Capital
  Retained Earnings
  Treasury Stock
  Accumulated Other Comprehensive Income
TOTAL SHAREHOLDERS' EQUITY

TOTAL LIABILITIES & EQUITY
```

### JSON Template

```json
{
  "statement": "balance_sheet",
  "as_of": "YYYY-MM-DD",
  "currency": "USD",
  "assets": {
    "current": {
      "cash_equivalents": 0.0,
      "short_term_investments": 0.0,
      "accounts_receivable_net": 0.0,
      "inventory": 0.0,
      "prepaid_expenses": 0.0,
      "other_current": 0.0,
      "total_current_assets": 0.0
    },
    "non_current": {
      "ppe_net": 0.0,
      "intangible_assets_net": 0.0,
      "long_term_investments": 0.0,
      "goodwill": 0.0,
      "other_non_current": 0.0,
      "total_non_current_assets": 0.0
    },
    "total_assets": 0.0
  },
  "liabilities": {
    "current": {
      "accounts_payable": 0.0,
      "accrued_liabilities": 0.0,
      "short_term_debt": 0.0,
      "current_ltd": 0.0,
      "deferred_revenue": 0.0,
      "other_current": 0.0,
      "total_current_liabilities": 0.0
    },
    "non_current": {
      "long_term_debt": 0.0,
      "deferred_tax_liabilities": 0.0,
      "pension_obligations": 0.0,
      "other_non_current": 0.0,
      "total_non_current_liabilities": 0.0
    },
    "total_liabilities": 0.0
  },
  "equity": {
    "common_stock": 0.0,
    "additional_paid_in_capital": 0.0,
    "retained_earnings": 0.0,
    "treasury_stock": 0.0,
    "accumulated_oci": 0.0,
    "total_equity": 0.0
  },
  "total_liabilities_and_equity": 0.0
}
```

## 3. Cash Flow Statement

### Structure

```
OPERATING ACTIVITIES
  Net Income
  Adjustments for non-cash items:
    Depreciation & Amortization
    Stock-based Compensation
    Deferred Taxes
  Changes in working capital:
    (Increase)/Decrease in Accounts Receivable
    (Increase)/Decrease in Inventory
    Increase/(Decrease) in Accounts Payable
    Increase/(Decrease) in Accrued Liabilities
    Other Working Capital Changes
  Net Cash from Operating Activities

INVESTING ACTIVITIES
  Capital Expenditures (CapEx)
  Purchase of Investments
  Proceeds from Sale of Investments
  Acquisitions (net of cash)
  Other Investing Activities
  Net Cash from Investing Activities

FINANCING ACTIVITIES
  Proceeds from Debt Issuance
  Repayment of Debt
  Issuance of Common Stock
  Share Repurchases
  Dividends Paid
  Other Financing Activities
  Net Cash from Financing Activities

Net Change in Cash
Beginning Cash Balance
Ending Cash Balance
```

### JSON Template

```json
{
  "statement": "cash_flow",
  "period": {
    "start": "YYYY-MM-DD",
    "end": "YYYY-MM-DD",
    "type": "monthly|quarterly|annual"
  },
  "currency": "USD",
  "operating": {
    "net_income": 0.0,
    "adjustments": {
      "depreciation_amortization": 0.0,
      "stock_based_compensation": 0.0,
      "deferred_taxes": 0.0
    },
    "working_capital_changes": {
      "accounts_receivable": 0.0,
      "inventory": 0.0,
      "accounts_payable": 0.0,
      "accrued_liabilities": 0.0,
      "other": 0.0
    },
    "net_operating": 0.0
  },
  "investing": {
    "capital_expenditures": 0.0,
    "purchase_investments": 0.0,
    "sale_investments": 0.0,
    "acquisitions": 0.0,
    "other": 0.0,
    "net_investing": 0.0
  },
  "financing": {
    "debt_issuance": 0.0,
    "debt_repayment": 0.0,
    "stock_issuance": 0.0,
    "share_repurchases": 0.0,
    "dividends_paid": 0.0,
    "other": 0.0,
    "net_financing": 0.0
  },
  "net_change_in_cash": 0.0,
  "beginning_cash": 0.0,
  "ending_cash": 0.0
}
```

## 4. Validation Rules

### Cross-Statement Checks

| Check | Rule | Severity |
|---|---|---|
| Balance Sheet Equation | Assets = Liabilities + Equity | Critical |
| Cash Reconciliation | Ending Cash (CF) = Cash (BS) | Critical |
| Net Income Link | Net Income (P&L) = Net Income (CF Operating) | Critical |
| Retained Earnings | Prior RE + Net Income - Dividends = Current RE | High |
| Working Capital | BS Current Assets - BS Current Liabilities = CF Working Capital basis | Medium |

### Completeness Checks

- All required sections must have values (zero is acceptable, null is not)
- Period dates must be consistent across statements
- Currency must be consistent across statements
- Totals must equal the sum of their sub-items
