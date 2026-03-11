use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::entities::Department;

/// File-based persistence store for [`Department`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/departments/{dept-id}/department.json
/// {base_dir}/projects/{project-id}/departments/{dept-id}/agents/
/// {base_dir}/projects/{project-id}/departments/{dept-id}/tasks/
/// {base_dir}/projects/{project-id}/departments/{dept-id}/episodes/
/// ```
#[derive(Debug, Clone)]
pub struct DepartmentStore {
    base_dir: PathBuf,
}

impl DepartmentStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// `{base_dir}/projects/{project_id}/departments/`
    fn departments_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("departments")
    }

    /// `{base_dir}/projects/{project_id}/departments/{dept_id}/`
    fn department_dir(&self, project_id: &str, dept_id: &str) -> PathBuf {
        self.departments_dir(project_id).join(dept_id)
    }

    /// Create the full directory structure for a department including subdirectories.
    pub async fn ensure_dirs(&self, project_id: &str, dept_id: &str) -> Result<()> {
        let dir = self.department_dir(project_id, dept_id);
        for sub in ["agents", "tasks", "episodes"] {
            fs::create_dir_all(dir.join(sub)).await.with_context(|| {
                format!(
                    "failed to create department subdirectory {sub}: {}",
                    dir.display()
                )
            })?;
        }
        Ok(())
    }

    /// List all departments under a project.
    pub async fn list_departments(&self, project_id: &str) -> Result<Vec<Department>> {
        let dir = self.departments_dir(project_id);
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut departments = Vec::new();
        let mut entries = match fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(e).with_context(|| {
                    format!("failed to read departments directory: {}", dir.display())
                })
            }
        };

        while let Some(entry) = entries
            .next_entry()
            .await
            .with_context(|| "failed to iterate departments directory")?
        {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let json_path = path.join("department.json");
            if !json_path.exists() {
                continue;
            }
            match read_json::<Department>(&json_path).await {
                Ok(dept) => departments.push(dept),
                Err(e) => {
                    warn!(
                        "skipping malformed department file {}: {e:#}",
                        json_path.display()
                    );
                }
            }
        }

        Ok(departments)
    }

    /// Read a single department.
    pub async fn get_department(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> Result<Option<Department>> {
        let json_path = self
            .department_dir(project_id, dept_id)
            .join("department.json");
        if !json_path.exists() {
            return Ok(None);
        }
        let dept = read_json::<Department>(&json_path)
            .await
            .with_context(|| format!("failed to read department {dept_id}"))?;
        Ok(Some(dept))
    }

    /// Write (create or overwrite) `department.json`.
    pub async fn save_department(&self, dept: &Department) -> Result<()> {
        self.ensure_dirs(&dept.project_id, &dept.id).await?;
        let json_path = self
            .department_dir(&dept.project_id, &dept.id)
            .join("department.json");
        write_json(&json_path, dept)
            .await
            .with_context(|| format!("failed to save department {}", dept.id))?;
        Ok(())
    }

    /// Remove the entire department directory.
    pub async fn delete_department(&self, project_id: &str, dept_id: &str) -> Result<()> {
        let dir = self.department_dir(project_id, dept_id);
        if dir.exists() {
            fs::remove_dir_all(&dir).await.with_context(|| {
                format!(
                    "failed to delete department directory: {}",
                    dir.display()
                )
            })?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

async fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<T> {
    let data = fs::read_to_string(path)
        .await
        .with_context(|| format!("failed to read file: {}", path.display()))?;
    let value = serde_json::from_str(&data)
        .with_context(|| format!("failed to parse JSON from: {}", path.display()))?;
    Ok(value)
}

async fn write_json<T: serde::Serialize>(path: &std::path::Path, value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value)
        .with_context(|| format!("failed to serialize JSON for: {}", path.display()))?;
    fs::write(path, format!("{json}\n"))
        .await
        .with_context(|| format!("failed to write file: {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::path::PathBuf;
    use crate::domain::project::entities::{DepartmentCategory, DepartmentSettings};

    fn sample_department(project_id: &str, dept_id: &str) -> Department {
        Department {
            id: dept_id.to_string(),
            project_id: project_id.to_string(),
            name: format!("Department {dept_id}"),
            description: None,
            category: DepartmentCategory::Backend,
            workdir: PathBuf::from("/tmp/test"),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings::default(),
        }
    }

    #[tokio::test]
    async fn save_and_get_department() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());
        let dept = sample_department("p1", "d1");

        store.save_department(&dept).await.unwrap();
        let loaded = store.get_department("p1", "d1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().name, "Department d1");
    }

    #[tokio::test]
    async fn ensure_dirs_creates_subdirs() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());

        store.ensure_dirs("p1", "d1").await.unwrap();

        let dept_dir = tmp.path().join("projects/p1/departments/d1");
        assert!(dept_dir.join("agents").exists());
        assert!(dept_dir.join("tasks").exists());
        assert!(dept_dir.join("episodes").exists());
    }

    #[tokio::test]
    async fn list_departments_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());
        let departments = store.list_departments("p1").await.unwrap();
        assert!(departments.is_empty());
    }

    #[tokio::test]
    async fn list_departments_multiple() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());

        store
            .save_department(&sample_department("p1", "d1"))
            .await
            .unwrap();
        store
            .save_department(&sample_department("p1", "d2"))
            .await
            .unwrap();

        let departments = store.list_departments("p1").await.unwrap();
        assert_eq!(departments.len(), 2);
    }

    #[tokio::test]
    async fn get_nonexistent_department() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());
        let result = store.get_department("p1", "nope").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn delete_department() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());
        let dept = sample_department("p1", "d1");

        store.save_department(&dept).await.unwrap();
        assert!(store.get_department("p1", "d1").await.unwrap().is_some());

        store.delete_department("p1", "d1").await.unwrap();
        assert!(store.get_department("p1", "d1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = DepartmentStore::new(tmp.path().to_path_buf());
        store.delete_department("p1", "nope").await.unwrap();
    }
}
