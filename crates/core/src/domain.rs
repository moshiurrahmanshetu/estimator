//! Phase 3 domain types: clients, projects and the dashboard summary.
//!
//! Shared by the Axum server and the Tauri desktop app. The TypeScript
//! mirrors live in `frontend/src/api/types.ts`.
//!
//! Money and area are NEVER floating point: they are stored as scaled
//! integers (hundredths) in both deployments — DECIMAL(18,2) on MySQL,
//! INTEGER on SQLite. API request fields accept decimal *strings* so no
//! precision is lost in transit; responses expose the scaled integer.

use serde::{Deserialize, Serialize};

use crate::types::validation::clean_optional;

/// Decimal scale used for money and area: hundredths of the major unit.
pub const DECIMAL_SCALE: i64 = 100;

/// Maximum accepted value for money/area fields (minor units).
const MAX_MINOR_UNITS: i64 = 9_000_000_000_000_000; // ~9e16 minor = 9e14 major

/// Parse a user-entered decimal string ("1234.5") into scaled minor units
/// ("1234.50" -> 123450). Accepts up to two decimal places, no exponent,
/// optional leading `+`/`-`. Returns Err with a human-readable reason.
pub fn parse_scaled_decimal(input: &str) -> Result<i64, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("value is required".to_owned());
    }
    let (negative, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let mut parts = digits.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some()
        || int_part.is_empty()
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || frac_part
            .is_some_and(|f| f.is_empty() || f.len() > 2 || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("expected a number with at most 2 decimal places".to_owned());
    }
    let int_val: i64 = int_part
        .parse()
        .map_err(|_| "number is too large".to_owned())?;
    let mut minor = int_val
        .checked_mul(DECIMAL_SCALE)
        .ok_or_else(|| "number is too large".to_owned())?;
    if let Some(frac) = frac_part {
        let frac_val: i64 = frac
            .parse::<i64>()
            .map_err(|_| "expected a number with at most 2 decimal places".to_owned())?;
        minor = minor
            .checked_add(if frac.len() == 1 {
                frac_val * 10
            } else {
                frac_val
            })
            .ok_or_else(|| "number is too large".to_owned())?;
    }
    if negative {
        minor = -minor;
    }
    if minor.abs() > MAX_MINOR_UNITS {
        return Err("number is too large".to_owned());
    }
    Ok(minor)
}

/// Format scaled minor units as a decimal string with exactly two places.
pub fn format_scaled_decimal(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    format!("{}{}.{:02}", sign, abs / 100, abs % 100)
}

/// Validate a `YYYY-MM-DD` calendar date (real month/day, leap-aware).
pub fn is_valid_iso_date(value: &str) -> bool {
    let b = value.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    if !b
        .iter()
        .enumerate()
        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = value[0..4].parse::<i64>() else {
        return false;
    };
    let Ok(month) = value[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = value[8..10].parse::<u32>() else {
        return false;
    };
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let dim = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    day <= dim[(month - 1) as usize]
}

/// A single field-level validation problem; `field` matches the request key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

fn field_error(field: &str, message: impl Into<String>) -> FieldError {
    FieldError {
        field: field.to_owned(),
        message: message.into(),
    }
}

fn clean(value: &Option<String>) -> Option<String> {
    clean_optional(value.clone())
}

fn check_len(errors: &mut Vec<FieldError>, field: &str, value: &Option<String>, max: usize) {
    if let Some(v) = value {
        if v.chars().count() > max {
            errors.push(field_error(
                field,
                format!("must be at most {max} characters"),
            ));
        }
    }
}

// ---------- clients ----------

/// Client record as exposed to clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    pub organization_id: String,
    pub name: String,
    pub company: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
    pub is_archived: bool,
    /// Optimistic-lock version; send back on update.
    pub version: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Shared editable client fields (create and update payloads).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ClientInput {
    pub name: String,
    pub company: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateClientRequest {
    #[serde(flatten)]
    pub input: ClientInput,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateClientRequest {
    #[serde(flatten)]
    pub input: ClientInput,
    /// Expected current version — a stale edit is rejected.
    pub version: i64,
}

/// Validated, normalized client fields ready for persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientValues {
    pub name: String,
    pub company: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
}

/// Validate and normalize a [`ClientInput`]. Returns all field errors found.
pub fn parse_client_input(input: &ClientInput) -> Result<ClientValues, Vec<FieldError>> {
    let mut errors = Vec::new();

    let name = input.name.trim().to_owned();
    if name.is_empty() {
        errors.push(field_error("name", "name is required"));
    } else if name.chars().count() > 200 {
        errors.push(field_error("name", "must be at most 200 characters"));
    }

    let company = clean(&input.company);
    let phone = clean(&input.phone);
    let email = clean(&input.email);
    let address = clean(&input.address);
    let notes = clean(&input.notes);

    check_len(&mut errors, "company", &company, 200);
    check_len(&mut errors, "phone", &phone, 50);
    check_len(&mut errors, "address", &address, 500);
    check_len(&mut errors, "notes", &notes, 5000);

    if let Some(e) = &email {
        if !crate::types::validation::is_valid_email(e) {
            errors.push(field_error("email", "invalid email address"));
        }
    }

    if errors.is_empty() {
        Ok(ClientValues {
            name,
            company,
            phone,
            email,
            address,
            notes,
        })
    } else {
        Err(errors)
    }
}

// ---------- projects ----------

/// Construction project type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectType {
    Residential,
    Commercial,
    Apartment,
    Industrial,
    RoadHighway,
    Bridge,
    BoundaryWall,
    Interior,
    #[default]
    Other,
}

impl ProjectType {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjectType::Residential => "residential",
            ProjectType::Commercial => "commercial",
            ProjectType::Apartment => "apartment",
            ProjectType::Industrial => "industrial",
            ProjectType::RoadHighway => "road_highway",
            ProjectType::Bridge => "bridge",
            ProjectType::BoundaryWall => "boundary_wall",
            ProjectType::Interior => "interior",
            ProjectType::Other => "other",
        }
    }

    pub const ALL: [ProjectType; 9] = [
        ProjectType::Residential,
        ProjectType::Commercial,
        ProjectType::Apartment,
        ProjectType::Industrial,
        ProjectType::RoadHighway,
        ProjectType::Bridge,
        ProjectType::BoundaryWall,
        ProjectType::Interior,
        ProjectType::Other,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

/// Project lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    #[default]
    Planning,
    Estimating,
    Ongoing,
    OnHold,
    Completed,
    Cancelled,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjectStatus::Planning => "planning",
            ProjectStatus::Estimating => "estimating",
            ProjectStatus::Ongoing => "ongoing",
            ProjectStatus::OnHold => "on_hold",
            ProjectStatus::Completed => "completed",
            ProjectStatus::Cancelled => "cancelled",
        }
    }

    /// Statuses counted as "active" on the dashboard (not finished/cancelled).
    pub fn is_active(self) -> bool {
        !matches!(self, ProjectStatus::Completed | ProjectStatus::Cancelled)
    }

    pub const ALL: [ProjectStatus; 6] = [
        ProjectStatus::Planning,
        ProjectStatus::Estimating,
        ProjectStatus::Ongoing,
        ProjectStatus::OnHold,
        ProjectStatus::Completed,
        ProjectStatus::Cancelled,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

/// Unit for land/construction areas. Stored exactly as entered — no
/// conversion happens in this phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaUnit {
    SqFt,
    SqM,
}

impl AreaUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            AreaUnit::SqFt => "sq_ft",
            AreaUnit::SqM => "sq_m",
        }
    }

    pub const ALL: [AreaUnit; 2] = [AreaUnit::SqFt, AreaUnit::SqM];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

/// Project record as exposed to clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub organization_id: String,
    pub code: String,
    pub name: String,
    pub client_id: Option<String>,
    /// Joined client name for display; `None` when unset or client archived.
    pub client_name: Option<String>,
    pub location: Option<String>,
    pub project_type: ProjectType,
    pub building_type: Option<String>,
    pub floors: Option<i64>,
    /// Scaled minor units (hundredths of `land_unit`).
    pub land_area: Option<i64>,
    pub land_unit: Option<AreaUnit>,
    /// Scaled minor units (hundredths of `construction_unit`).
    pub construction_area: Option<i64>,
    pub construction_unit: Option<AreaUnit>,
    /// ISO `YYYY-MM-DD` dates.
    pub start_date: Option<String>,
    pub expected_end_date: Option<String>,
    pub status: ProjectStatus,
    /// Estimated budget in scaled minor units of the org currency.
    pub estimated_budget: Option<i64>,
    pub notes: Option<String>,
    pub is_archived: bool,
    /// Optimistic-lock version; send back on update.
    pub version: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Shared editable project fields (create and update payloads).
/// Decimal fields are strings; see [`parse_project_input`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProjectInput {
    pub code: String,
    pub name: String,
    pub client_id: Option<String>,
    pub location: Option<String>,
    pub project_type: ProjectType,
    pub building_type: Option<String>,
    pub floors: Option<i64>,
    pub land_area: Option<String>,
    pub land_unit: Option<AreaUnit>,
    pub construction_area: Option<String>,
    pub construction_unit: Option<AreaUnit>,
    pub start_date: Option<String>,
    pub expected_end_date: Option<String>,
    pub status: ProjectStatus,
    pub estimated_budget: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProjectRequest {
    #[serde(flatten)]
    pub input: ProjectInput,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProjectRequest {
    #[serde(flatten)]
    pub input: ProjectInput,
    /// Expected current version — a stale edit is rejected.
    pub version: i64,
}

/// Validated, normalized project fields ready for persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectValues {
    pub code: String,
    pub name: String,
    pub client_id: Option<String>,
    pub location: Option<String>,
    pub project_type: ProjectType,
    pub building_type: Option<String>,
    pub floors: Option<i64>,
    pub land_area: Option<i64>,
    pub land_unit: Option<AreaUnit>,
    pub construction_area: Option<i64>,
    pub construction_unit: Option<AreaUnit>,
    pub start_date: Option<String>,
    pub expected_end_date: Option<String>,
    pub status: ProjectStatus,
    pub estimated_budget: Option<i64>,
    pub notes: Option<String>,
}

fn parse_area(
    errors: &mut Vec<FieldError>,
    area_field: &str,
    unit_field: &str,
    area: &Option<String>,
    unit: &Option<AreaUnit>,
) -> Option<i64> {
    match (clean(area), *unit) {
        (Some(a), Some(_)) => match parse_scaled_decimal(&a) {
            Ok(v) if v >= 0 => Some(v),
            Ok(_) => {
                errors.push(field_error(area_field, "must not be negative"));
                None
            }
            Err(m) => {
                errors.push(field_error(area_field, m));
                None
            }
        },
        (Some(_), None) => {
            errors.push(field_error(
                unit_field,
                "unit is required when an area is set",
            ));
            None
        }
        (None, Some(_)) => {
            errors.push(field_error(
                area_field,
                "area is required when a unit is set",
            ));
            None
        }
        (None, None) => None,
    }
}

/// Validate and normalize a [`ProjectInput`]. Returns all field errors found.
pub fn parse_project_input(input: &ProjectInput) -> Result<ProjectValues, Vec<FieldError>> {
    let mut errors = Vec::new();

    let code = input.code.trim().to_owned();
    if code.is_empty() {
        errors.push(field_error("code", "project code is required"));
    } else if code.chars().count() > 50 {
        errors.push(field_error("code", "must be at most 50 characters"));
    } else if !code
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '/')
    {
        errors.push(field_error(
            "code",
            "only letters, digits, '-', '_' and '/' are allowed",
        ));
    }

    let name = input.name.trim().to_owned();
    if name.is_empty() {
        errors.push(field_error("name", "name is required"));
    } else if name.chars().count() > 200 {
        errors.push(field_error("name", "must be at most 200 characters"));
    }

    let location = clean(&input.location);
    let building_type = clean(&input.building_type);
    let notes = clean(&input.notes);
    let client_id = clean(&input.client_id);

    check_len(&mut errors, "location", &location, 500);
    check_len(&mut errors, "building_type", &building_type, 200);
    check_len(&mut errors, "notes", &notes, 5000);

    if let Some(f) = input.floors {
        if !(0..=200).contains(&f) {
            errors.push(field_error("floors", "must be between 0 and 200"));
        }
    }

    let land_area = parse_area(
        &mut errors,
        "land_area",
        "land_unit",
        &input.land_area,
        &input.land_unit,
    );
    let construction_area = parse_area(
        &mut errors,
        "construction_area",
        "construction_unit",
        &input.construction_area,
        &input.construction_unit,
    );

    let start_date = clean(&input.start_date);
    let expected_end_date = clean(&input.expected_end_date);
    for (field, value) in [
        ("start_date", &start_date),
        ("expected_end_date", &expected_end_date),
    ] {
        if let Some(d) = value {
            if !is_valid_iso_date(d) {
                errors.push(field_error(field, "expected a valid YYYY-MM-DD date"));
            }
        }
    }
    if let (Some(s), Some(e)) = (&start_date, &expected_end_date) {
        if is_valid_iso_date(s) && is_valid_iso_date(e) && e < s {
            errors.push(field_error(
                "expected_end_date",
                "must not be before the start date",
            ));
        }
    }

    let estimated_budget = match clean(&input.estimated_budget) {
        Some(b) => match parse_scaled_decimal(&b) {
            Ok(v) if v >= 0 => Some(v),
            Ok(_) => {
                errors.push(field_error("estimated_budget", "must not be negative"));
                None
            }
            Err(m) => {
                errors.push(field_error("estimated_budget", m));
                None
            }
        },
        None => None,
    };

    if errors.is_empty() {
        Ok(ProjectValues {
            code,
            name,
            client_id,
            location,
            project_type: input.project_type,
            building_type,
            floors: input.floors,
            land_area,
            land_unit: input.land_unit,
            construction_area,
            construction_unit: input.construction_unit,
            start_date,
            expected_end_date,
            status: input.status,
            estimated_budget,
            notes,
        })
    } else {
        Err(errors)
    }
}

// ---------- list / dashboard ----------

/// Query parameters for the project list (shared by HTTP query string and
/// the desktop command argument).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListProjectsRequest {
    pub search: Option<String>,
    pub status: Option<ProjectStatus>,
    pub project_type: Option<ProjectType>,
    pub include_archived: Option<bool>,
    /// One of: name, code, status, project_type, start_date, updated_at,
    /// created_at, estimated_budget. Defaults to updated_at.
    pub sort: Option<String>,
    /// "asc" or "desc". Defaults to desc for updated_at, asc otherwise.
    pub order: Option<String>,
    /// 1-based page number. Defaults to 1.
    pub page: Option<i64>,
    /// Page size 1..=100. Defaults to 20.
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectListResponse {
    pub items: Vec<Project>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

/// Organization dashboard aggregates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardSummary {
    /// All non-archived projects.
    pub total_projects: i64,
    /// Non-archived projects whose status is not completed/cancelled.
    pub active_projects: i64,
    /// Non-archived projects with status completed.
    pub completed_projects: i64,
    /// Sum of estimated budgets (scaled minor units, org currency).
    pub total_budget: i64,
    /// Most recently updated non-archived projects (max 5).
    pub recent_projects: Vec<Project>,
    /// ISO 4217 currency code of the organization.
    pub currency_code: String,
}

/// Error payload returned by Tauri commands. Serializes to
/// `{ "message": ..., "fields": [...] }`; the frontend maps `fields` onto
/// form inputs. Non-validation failures simply omit `fields`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandError {
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<FieldError>>,
}

impl CommandError {
    pub fn new(message: impl Into<String>) -> Self {
        CommandError {
            message: message.into(),
            fields: None,
        }
    }

    pub fn validation(fields: Vec<FieldError>) -> Self {
        let message = fields
            .first()
            .map(|f| format!("{}: {}", f.field, f.message))
            .unwrap_or_else(|| "validation failed".to_owned());
        CommandError {
            message,
            fields: Some(fields),
        }
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_decimal_round_trip() {
        assert_eq!(parse_scaled_decimal("0").unwrap(), 0);
        assert_eq!(parse_scaled_decimal("1").unwrap(), 100);
        assert_eq!(parse_scaled_decimal("1234.5").unwrap(), 123450);
        assert_eq!(parse_scaled_decimal("1234.56").unwrap(), 123456);
        assert!(parse_scaled_decimal(".5").is_err());
        assert!(parse_scaled_decimal("1.234").is_err());
        assert!(parse_scaled_decimal("abc").is_err());
        assert!(parse_scaled_decimal("").is_err());
        assert_eq!(parse_scaled_decimal("-2.5").unwrap(), -250);
        assert_eq!(format_scaled_decimal(123456), "1234.56");
        assert_eq!(format_scaled_decimal(-250), "-2.50");
        assert_eq!(format_scaled_decimal(0), "0.00");
    }

    #[test]
    fn iso_date_validation() {
        assert!(is_valid_iso_date("2026-02-28"));
        assert!(is_valid_iso_date("2024-02-29")); // leap
        assert!(!is_valid_iso_date("2026-02-29")); // not leap
        assert!(!is_valid_iso_date("2026-13-01"));
        assert!(!is_valid_iso_date("2026-00-10"));
        assert!(!is_valid_iso_date("2026-1-1"));
        assert!(!is_valid_iso_date("not-a-date"));
    }

    #[test]
    fn client_validation_collects_field_errors() {
        let input = ClientInput {
            name: "  ".to_owned(),
            email: Some("bad-email".to_owned()),
            ..Default::default()
        };
        let errors = parse_client_input(&input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "name"));
        assert!(errors.iter().any(|e| e.field == "email"));

        let ok = parse_client_input(&ClientInput {
            name: "  Acme  ".to_owned(),
            company: Some("  ".to_owned()),
            email: Some("a@b.co".to_owned()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(ok.name, "Acme");
        assert_eq!(ok.company, None); // blank -> None
        assert_eq!(ok.email.as_deref(), Some("a@b.co"));
    }

    #[test]
    fn project_validation() {
        let base = ProjectInput {
            code: "PRJ-001".to_owned(),
            name: "Tower".to_owned(),
            project_type: ProjectType::Residential,
            status: ProjectStatus::Planning,
            ..Default::default()
        };
        let ok = parse_project_input(&base).unwrap();
        assert_eq!(ok.code, "PRJ-001");

        // end before start rejected
        let mut bad = base.clone();
        bad.start_date = Some("2026-05-01".to_owned());
        bad.expected_end_date = Some("2026-04-01".to_owned());
        let errors = parse_project_input(&bad).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "expected_end_date"));

        // area without unit rejected
        let mut bad2 = base.clone();
        bad2.land_area = Some("1200".to_owned());
        let errors2 = parse_project_input(&bad2).unwrap_err();
        assert!(errors2.iter().any(|e| e.field == "land_unit"));

        // area + unit + budget parse to minor units
        let mut good = base.clone();
        good.land_area = Some("1200.5".to_owned());
        good.land_unit = Some(AreaUnit::SqM);
        good.construction_area = Some("5000".to_owned());
        good.construction_unit = Some(AreaUnit::SqFt);
        good.estimated_budget = Some("1500000.75".to_owned());
        let parsed = parse_project_input(&good).unwrap();
        assert_eq!(parsed.land_area, Some(120050));
        assert_eq!(parsed.construction_area, Some(500000));
        assert_eq!(parsed.estimated_budget, Some(150000075));
        assert_eq!(parsed.land_unit, Some(AreaUnit::SqM));
    }

    #[test]
    fn enums_serialize_snake_case() {
        assert_eq!(
            serde_json::to_string(&ProjectType::RoadHighway).unwrap(),
            "\"road_highway\""
        );
        assert_eq!(
            serde_json::to_string(&ProjectStatus::OnHold).unwrap(),
            "\"on_hold\""
        );
        assert_eq!(serde_json::to_string(&AreaUnit::SqFt).unwrap(), "\"sq_ft\"");
    }
}
