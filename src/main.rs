use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, patch},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

const DB_FILE: &str = "todos.json";

#[derive(Debug)]
enum ApiError {
    NotFound,
    InternalServerError,
    BadRequest(String),
}
#[derive(Debug, Serialize, Deserialize, Clone)]
struct Todo {
    id: Uuid,
    title: String,
}

#[derive(Debug, Deserialize)]
struct CreateTodo {
    title: String,
}

type AppState = Arc<Mutex<Vec<Todo>>>;

// 🔥 This is the key part
// Convert our custom error into an HTTP response
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::NotFound => (StatusCode::NOT_FOUND, "Resource not found".to_string()),
            ApiError::InternalServerError => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong".to_string(),
            ),
            ApiError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
        };

        let body = Json(json!({
            "error": message
        }));

        (status, body).into_response()
    }
}

fn load_todos() -> Vec<Todo> {
    match std::fs::read_to_string(DB_FILE) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
        Err(_) => vec![],
    }
}

fn save_todo(todos: &Vec<Todo>) -> Result<(), ApiError> {
    let json = serde_json::to_string_pretty(todos).map_err(|_| ApiError::InternalServerError)?;

    std::fs::write(DB_FILE, json).map_err(|_| ApiError::InternalServerError)?;

    Ok(())
}

// ---------------- ROUTES ----------------

async fn health_check() -> &'static str {
    "OK"
}

async fn delete_todo(
    Path(id): Path<Uuid>,
    State(state): State<AppState>,
) -> Result<String, ApiError> {
    let mut todos = state.lock().map_err(|_| ApiError::InternalServerError)?;

    let t = todos.iter().position(|t| t.id == id);

    match t {
        Some(idx) => {
            todos.remove(idx);
            save_todo(&todos)?;
            Ok("IT worked".to_string())
        }
        None => return Err(ApiError::BadRequest("Not found".into())),
    }
}

async fn get_todo_by_id(
    Path(id): Path<Uuid>,
    State(state): State<AppState>,
) -> Result<Json<Todo>, ApiError> {
    let todos = state.lock().map_err(|_| ApiError::InternalServerError)?;

    let todo = todos
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .ok_or(ApiError::NotFound)?;

    Ok(Json(todo))
}

async fn get_todos(State(state): State<AppState>) -> Json<Vec<Todo>> {
    let todos = state.lock().unwrap();
    Json(todos.clone())
}

async fn create_task(
    State(state): State<AppState>,
    Json(payload): Json<CreateTodo>,
) -> Result<Json<Todo>, ApiError> {
    if payload.title.trim().is_empty() {
        return Err(ApiError::BadRequest("Title cannot be empty".into()));
    }

    let mut todos = state.lock().map_err(|_| ApiError::InternalServerError)?;

    let todo = Todo {
        id: Uuid::new_v4(),
        title: payload.title,
    };

    todos.push(todo.clone());

    save_todo(&todos)?;

    Ok(Json(todo))
}

async fn update_todo(
    Path(id): Path<Uuid>,
    State(state): State<AppState>,
    Json(payload): Json<CreateTodo>,
) -> Result<Json<Todo>, ApiError> {
    if payload.title.trim().is_empty() {
        return Err(ApiError::BadRequest("Title cannot be empty".into()));
    };

    let mut todos = state.lock().map_err(|_| ApiError::InternalServerError)?;

    let t = todos.iter_mut().find(|task| task.id == id);

    match t {
        Some(found_task) => {
            found_task.title = payload.title;
            let updated = found_task.clone();
            save_todo(&todos)?;
            Ok(Json(updated))
        }
        None => Err(ApiError::BadRequest("Task was not found".into())),
    }
}

fn create_app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health_check))
        .route("/todos", get(get_todos).post(create_task))
        .route("/todos/{id}", get(get_todo_by_id))
        .route("/todos/{id}", delete(delete_todo))
        .route("/todos/{id}", patch(update_todo))
        .with_state(state)
}

#[tokio::main]
async fn main() {
    // Initial in-memory data
    let todos: Vec<Todo> = load_todos();
    let state = Arc::new(Mutex::new(todos));

    let app = create_app(state);

    let addr: SocketAddr = "0.0.0.0:8080".parse().unwrap();
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind");

    println!("Server running on http://{}", addr);

    axum::serve(listener, app).await.expect("Server failed");
}
