//! Paging for growing lists (CLAUDE.md rule 11): C# `BaseFilterModel` + `PagedResult<T>`.
//!
//! The C# slices treat absent values differently (Promotions pages only when both are positive; Employees
//! defaults the page to 1 once a size is given), so the fields stay optional and each slice keeps its rule.
//! [`BaseFilter::page`] is the common "both positive" rule.

use serde::Serialize;

use crate::extract::QueryParams;

/// `PageNumber`, `PageSize`, `SearchTerm` of a `[FromQuery]` filter model (C# `BaseFilterModel`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseFilter {
    /// 1-based page.
    pub page_number: Option<i32>,
    /// Page size.
    pub page_size: Option<i32>,
    /// Free-text search.
    pub search_term: Option<String>,
}

impl BaseFilter {
    /// Binds the three properties from the query. Errors are collected in `q`: call `q.finish()` after binding
    /// the derived model's own properties.
    pub fn bind(q: &mut QueryParams) -> Self {
        Self {
            page_number: q.property("PageNumber"),
            page_size: q.property("PageSize"),
            search_term: q.property("SearchTerm"),
        }
    }

    /// `(offset, limit)` when both values are positive, else `None` (no paging: return everything).
    pub fn page(&self) -> Option<(i64, i64)> {
        match (self.page_number, self.page_size) {
            (Some(number), Some(size)) if number > 0 && size > 0 => {
                Some(((i64::from(number) - 1) * i64::from(size), i64::from(size)))
            }
            _ => None,
        }
    }
}

/// `{ items, totalCount }` (C# `PagedResult<T>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedResult<T> {
    /// The page.
    pub items: Vec<T>,
    /// Rows across all pages.
    pub total_count: i32,
}
