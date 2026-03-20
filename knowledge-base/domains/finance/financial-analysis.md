---
domain: finance
sub_domain: analysis
audience: [financial-analyst, auditor, finance-reviewer]
keywords: [ratio-analysis, trend-analysis, variance-analysis, financial-analysis]
last-updated: 2026-03-20
---
# Financial Analysis Techniques

## 1. Ratio Analysis

### Liquidity Ratios

Measure the ability to meet short-term obligations.

| Ratio | Formula | Healthy Range |
|---|---|---|
| Current Ratio | Current Assets / Current Liabilities | 1.5 -- 3.0 |
| Quick Ratio | (Current Assets - Inventory) / Current Liabilities | 1.0 -- 2.0 |
| Cash Ratio | Cash & Equivalents / Current Liabilities | 0.5 -- 1.0 |
| Working Capital | Current Assets - Current Liabilities | Positive |

### Profitability Ratios

Measure the ability to generate earnings relative to revenue, assets, or equity.

| Ratio | Formula | Interpretation |
|---|---|---|
| Gross Margin | (Revenue - COGS) / Revenue | Higher = better pricing/cost control |
| Operating Margin | Operating Income / Revenue | Core business profitability |
| Net Profit Margin | Net Income / Revenue | Bottom-line profitability |
| ROA | Net Income / Total Assets | Asset utilization efficiency |
| ROE | Net Income / Shareholders' Equity | Return to equity holders |
| ROIC | NOPAT / Invested Capital | Overall capital efficiency |

### Leverage Ratios

Measure the degree of financing through debt.

| Ratio | Formula | Threshold |
|---|---|---|
| Debt-to-Equity | Total Debt / Total Equity | < 2.0 (industry-dependent) |
| Debt-to-Assets | Total Debt / Total Assets | < 0.6 |
| Interest Coverage | EBIT / Interest Expense | > 3.0 |
| Debt Service Coverage | EBITDA / Total Debt Service | > 1.25 |

### Efficiency Ratios

Measure how effectively assets are used.

| Ratio | Formula | Better |
|---|---|---|
| Asset Turnover | Revenue / Total Assets | Higher |
| Inventory Turnover | COGS / Average Inventory | Higher |
| Receivable Turnover | Revenue / Average AR | Higher |
| Days Sales Outstanding | 365 / Receivable Turnover | Lower |
| Days Inventory Outstanding | 365 / Inventory Turnover | Lower |

## 2. Trend Analysis

### Horizontal Analysis

Compare financial data across multiple periods to identify growth patterns.

```
Change Amount = Current Period - Base Period
Change %      = (Change Amount / Base Period) x 100
```

**Multi-Period Template:**

| Line Item | Year 1 (Base) | Year 2 | Year 2 % Change | Year 3 | Year 3 % Change |
|---|---|---|---|---|---|
| Revenue | $X | $Y | ((Y-X)/X)*100 | $Z | ((Z-X)/X)*100 |

### Vertical Analysis (Common-Size)

Express each line item as a percentage of a base figure within the same period.

- **Income Statement:** Each item as % of Revenue
- **Balance Sheet:** Each item as % of Total Assets

### Trend Indicators

| Signal | Condition | Action |
|---|---|---|
| Green | Metric improving or within target | Continue monitoring |
| Yellow | Metric flat or approaching threshold | Investigate root cause |
| Red | Metric declining or breaching threshold | Escalate, create remediation task |

## 3. Variance Analysis

### Budget vs Actual Framework

```
Variance = Actual - Budget
Favorable   : Revenue variance > 0 or Expense variance < 0
Unfavorable : Revenue variance < 0 or Expense variance > 0
```

### Variance Types

| Type | Formula | Purpose |
|---|---|---|
| Price Variance | (Actual Price - Standard Price) x Actual Qty | Measures pricing impact |
| Volume Variance | (Actual Qty - Standard Qty) x Standard Price | Measures quantity impact |
| Mix Variance | Shift in product/service mix effect | Measures composition impact |
| Efficiency Variance | (Actual Hours - Standard Hours) x Standard Rate | Measures productivity |

### Materiality Thresholds

| Variance Level | Threshold | Required Action |
|---|---|---|
| Immaterial | < 2% of budget | No action required |
| Notable | 2% -- 5% of budget | Document explanation |
| Significant | 5% -- 10% of budget | Manager review required |
| Critical | > 10% of budget | Executive review, remediation plan |

### Variance Report Template

```json
{
  "period": "YYYY-MM",
  "line_item": "Account Name",
  "budget": 0.0,
  "actual": 0.0,
  "variance_amount": 0.0,
  "variance_percent": 0.0,
  "classification": "favorable|unfavorable",
  "materiality": "immaterial|notable|significant|critical",
  "explanation": "",
  "action_required": ""
}
```

## 4. Agent Application

### Analysis Workflow

1. **Data Validation** -- Verify input data completeness and consistency
2. **Ratio Computation** -- Calculate relevant ratios based on available statements
3. **Trend Identification** -- Compare against prior periods and benchmarks
4. **Variance Detection** -- Flag material variances from budget or forecast
5. **Insight Generation** -- Summarize findings with actionable recommendations
6. **Report Assembly** -- Format results using standard templates

### Red Flags for Escalation

- Current ratio below 1.0
- Negative working capital trend for 3+ consecutive periods
- Operating margin declining more than 5pp year-over-year
- Budget variance exceeding 10% on any major line item
- Interest coverage ratio below 2.0
