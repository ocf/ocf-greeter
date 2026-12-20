use iced::Padding;
use iced::keyboard::{self, Key, key};
use iced::widget::{
    Id, Space, bottom, bottom_right, button, column, container, container::rounded_box, image,
    operation, pick_list, space, stack, svg, text, text_input,
};
use iced::{
    Color, ContentFit, Element, Event, Font, Length, Subscription, Task, Theme,
    alignment::{Horizontal, Vertical},
    border, color, font,
    theme::Palette,
    window,
};
use std::fs;
use std::path::Path;
use sys_info::{hostname, linux_os_release};
mod ipc;
mod sessions;
use clap::Parser;
use iced_aw::Spinner;
use jiff::{Timestamp, ZonedDateTime};
use std::env;
use std::time::Duration;
use tokio::net::lookup_host;

const OCF_THEME: Palette = Palette {
    background: color!(0xeff1f5),
    text: Color::BLACK,
    primary: color!(0x1e66f5),
    success: color!(0x40a02b),
    warning: color!(0xf7ecb5),
    danger: color!(0xa94442),
};

const FONT_OCF: Font = Font::with_name("IBM Plex Sans");
// const FONT_OCF_MONO: Font = Font::with_name("IBM Plex Mono");

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// directory containing the .desktop session files
    #[arg(short, long)]
    #[cfg_attr(debug_assertions, arg(default_value = "/var/empty"))]
    sessions_dir: String,

    /// the default session to launch
    #[arg(short, long)]
    #[cfg_attr(debug_assertions, arg(default_value = ""))]
    default_session: String,
}

#[derive(Default, Clone)]
enum LoginStatus {
    #[default]
    Idle,
    Loading,
    Complete,
}

#[derive(Debug, Clone)]
enum Message {
    UsernameUpdate(String),
    PasswordUpdate(String),
    Login,
    LoginFailure,
    LoginError(String),
    LoginSuccess,
    FocusNext,
    FocusPrevious,
    SessionSelected(sessions::DesktopSession),
    CheckCapsLock,
    ToggleOutOfOrder,
    Tick,
    NetworkUnreachable(String),
    NetworkReachable,
    TogglePasswordVisible,
    OpenRegistration,
}

#[derive(Default, Clone)]
struct State {
    username: String,
    password: String,
    sessions: Vec<sessions::DesktopSession>,
    selected_session: sessions::DesktopSession,
    error_text: String,
    login_status: LoginStatus,
    caps_lock_enabled: bool,
    out_of_order: bool,
    time: ZonedDateTime,
    last_modify_time: Timestamp,
    network_error_text: String,
    password_visible: bool,
}

const USERNAME_FIELD_ID: Id = Id::new("username_field_id");

const ASSETS_ROOT: &str = if !cfg!(debug_assertions) {
    "/etc/ocf-greeter"
} else {
    "assets"
};

const SHOW_PASSWORD_ICON_HIDDEN: &[u8] = include_bytes!(concat!(
    env!("COSMIC_ICONS_PATH"),
    "/share/icons/Cosmic/scalable/actions/document-properties-symbolic.svg"
));
const SHOW_PASSWORD_ICON_VISIBLE: &[u8] = include_bytes!(concat!(
    env!("COSMIC_ICONS_PATH"),
    "/share/icons/Cosmic/scalable/actions/image-red-eye-symbolic.svg"
));

const LOGIN_TIMEOUT: i64 = 120; // 2 minutes
const MAX_USERNAME_LEN: usize = 72;
const MAX_PASSWORD_LEN: usize = 512;

const WINDOW_DECORATIONS_ENABLED: bool = cfg!(debug_assertions);

async fn login_request(state: State) -> Message {
    let response = ipc::login(
        &state.selected_session.exec,
        state.username.clone(),
        state.password.clone(),
    )
    .await;
    println!("{:?}", response);

    match response {
        Ok(result) => match result {
            ipc::LoginResult::Success => Message::LoginSuccess,
            ipc::LoginResult::Failure => Message::LoginFailure,
        },
        Err(e) => {
            println!("ERROR: {}", e);
            Message::LoginError(e.to_string())
        }
    }
}

fn is_caps_lock_on() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/leds") else {
        return false;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };

        if name_str.ends_with("::capslock") {
            let brightness_path = entry.path().join("brightness");
            if let Ok(val) = fs::read_to_string(&brightness_path) {
                if val.trim() == "1" {
                    return true;
                }
            }
        }
    }

    false
}

const LDAP_URL: &str = "ldap.ocf.berkeley.edu:0";
async fn check_network_status() -> Message {
    let dns_error =
        Message::NetworkUnreachable("Network Offline: is the cable plugged in?".to_string());

    let Ok(mut addrs) = lookup_host(LDAP_URL).await else {
        return dns_error;
    };

    let Some(socket_addr) = addrs.next() else {
        return dns_error;
    };

    match ping::tokio::ping(socket_addr.ip(), Duration::from_secs(1)).await {
        Ok(_) => Message::NetworkReachable,
        Err(_) => Message::NetworkUnreachable("Network Error".to_string()),
    }
}

fn view(state: &State) -> Element<'_, Message> {
    let container_rounded_box =
        |theme: &Theme| container::rounded_box(theme).border(border::rounded(6));

    let pick_list_rounded = |theme: &Theme, status: pick_list::Status| pick_list::Style {
        border: border::rounded(6),
        ..pick_list::default(theme, status)
    };

    let container_rounded_danger = move |theme: &Theme| {
        let danger = container::danger(theme);
        let rounded = container_rounded_box(theme);

        container::Style {
            border: rounded.border,
            text_color: Some(Color::WHITE),
            ..danger
        }
    };
    let container_rounded_warning = move |theme: &Theme| {
        let warning = container::warning(theme);
        let rounded = container_rounded_box(theme);

        container::Style {
            border: rounded.border,
            text_color: Some(Color::BLACK),
            ..warning
        }
    };

    let svg_accent = |theme: &Theme, _status| svg::Style {
        color: Some(theme.extended_palette().secondary.base.color),
    };

    macro_rules! error_warning {
        ($error_text:expr) => {
            container(text($error_text))
                .padding(10)
                .style(container_rounded_warning)
                .width(Length::Fill)
        };
    }

    macro_rules! error_danger {
        ($error_text:expr) => {
            container(text($error_text))
                .padding(10)
                .style(container_rounded_danger)
                .width(Length::Fill)
        };
    }

    let errors: [Option<Element<'_, Message>>; 3] = [
        state
            .caps_lock_enabled
            .then(|| error_warning!("Caps Lock is Enabled").into()),
        (!state.error_text.is_empty()).then(|| error_danger!(&state.error_text).into()),
        (!state.network_error_text.is_empty())
            .then(|| error_danger!(&state.network_error_text).into()),
    ];
    let error_vec: Vec<Element<'_, Message>> = errors.into_iter().flatten().collect();

    let view: Element<'_, Message> = stack![
        image(if !state.out_of_order {
            format!("{}/background.png", ASSETS_ROOT)
        } else {
            format!("{}/out-of-order.png", ASSETS_ROOT)
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(ContentFit::Cover),
        if state.out_of_order {
            // don't show login boxes if marked out of order
            container(Space::new())
        } else if matches!(state.login_status, LoginStatus::Complete) {
            // show spinner and hide login boxes while the DE is starting
            container(
                container(Spinner::new())
                    .style(rounded_box)
                    .padding(10)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
        } else {
            container(
                container(
                    column![
                        container(
                            column![
                                text_input("Username", &state.username)
                                    .id(USERNAME_FIELD_ID)
                                    .on_input(Message::UsernameUpdate)
                                    .padding(10),
                                stack![
                                    text_input("Password", &state.password)
                                        .on_input(Message::PasswordUpdate)
                                        .secure(!state.password_visible)
                                        .padding(Padding::new(10.0).right(45.0)),
                                    container(
                                        button(
                                            svg(svg::Handle::from_memory(
                                                if !state.password_visible {
                                                    SHOW_PASSWORD_ICON_HIDDEN
                                                } else {
                                                    SHOW_PASSWORD_ICON_VISIBLE
                                                }
                                            ))
                                            .width(Length::Shrink)
                                            .height(Length::Shrink)
                                            .style(svg_accent)
                                        )
                                        .on_press(Message::TogglePasswordVisible)
                                        .style(button::background)
                                    )
                                    .padding(Padding::new(0.0).right(8.0))
                                    .align_x(Horizontal::Right)
                                    .align_y(Vertical::Center)
                                    .width(Length::Fill)
                                    .height(Length::Fill)
                                ],
                                space().height(5),
                                button(
                                    text("Login")
                                        .font(Font {
                                            weight: font::Weight::Semibold,
                                            ..FONT_OCF
                                        })
                                        .width(Length::Fill)
                                        .align_x(Horizontal::Center),
                                )
                                .on_press_maybe(
                                    matches!(state.login_status, LoginStatus::Idle)
                                        .then_some(Message::Login)
                                )
                                .padding(10),
                                button (
                                    text("Create an account")
                                        .font(Font {
                                            weight: font::Weight::Semibold,
                                            ..FONT_OCF
                                        })
                                        .color(Color::WHITE)
                                        .width(Length::Fill)
                                        .align_x(Horizontal::Center),
                                )
                                .on_press_maybe(
                                    matches!(state.login_status, LoginStatus::Idle)
                                        .then_some(Message::OpenRegistration)
                                )
                                .style(button::secondary)
                                .padding(10)
                            ]
                            .spacing(5)
                        )
                        .padding(20)
                        .style(container_rounded_box),
                        (!error_vec.is_empty()).then(|| column(error_vec).spacing(4))
                    ]
                    .spacing(5),
                )
                .width(400)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
        },
        bottom_right(
            pick_list(
                state.sessions.as_slice(),
                Some(&state.selected_session),
                Message::SessionSelected,
            )
            .style(pick_list_rounded)
        )
        .padding(5),
        container(
            column![
                text(state.time.strftime("%H:%M").to_string())
                    .size(105)
                    .font(Font {
                        weight: font::Weight::Semibold,
                        ..FONT_OCF
                    }),
                text(state.time.strftime("%-d %B %Y").to_string()).size(35)
            ]
            .align_x(Horizontal::Center)
        )
        .padding(Padding::new(25.0).left(45.0))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Vertical::Top)
        .align_x(Horizontal::Left),
        bottom(
            container(text(format!(
                "{} - {}",
                hostname().unwrap_or_else(|_| "unknown hostname".into()),
                linux_os_release()
                    .ok()
                    .and_then(|release| release.build_id)
                    .unwrap_or_else(|| "unknown build".into()),
            )))
            .padding(3)
            .style(container_rounded_box)
        )
        .padding(5)
    ]
    .into();

    if cfg!(feature = "debug_layout") {
        return view.explain(Color::BLACK);
    }
    view
}

fn update(state: &mut State, message: Message) -> Task<Message> {
    match message {
        Message::UsernameUpdate(content) => {
            // update last modified time
            state.last_modify_time = state.time.timestamp();

            if !(content.len() > MAX_USERNAME_LEN) {
                state.username = content;
            };
            Task::none()
        }
        Message::PasswordUpdate(content) => {
            // update last modified time
            state.last_modify_time = state.time.timestamp();

            if !(content.len() > MAX_PASSWORD_LEN) {
                state.password = content;
            };
            Task::none()
        }
        Message::Login => {
            match !matches!(state.login_status, LoginStatus::Idle)
                || state.username.is_empty()
                || state.password.is_empty()
            {
                false => {
                    state.login_status = LoginStatus::Loading;
                    state.password_visible = false;
                    Task::future(login_request(state.clone()))
                }
                true => Task::none(),
            }
        }
        Message::FocusNext => operation::focus_next(),
        Message::FocusPrevious => operation::focus_previous(),
        Message::SessionSelected(session) => {
            state.selected_session = session;
            Task::none()
        }
        Message::LoginSuccess => {
            state.login_status = LoginStatus::Complete;
            Task::none()
        }
        Message::LoginFailure => {
            state.login_status = LoginStatus::Idle;
            state.error_text = "Login Failed".into();
            Task::none()
        }
        Message::LoginError(error) => {
            state.login_status = LoginStatus::Idle;
            state.error_text = format!("Error: {}", error);
            println!("{:?}", error);
            Task::none()
        }
        Message::CheckCapsLock => {
            state.caps_lock_enabled = is_caps_lock_on();
            Task::none()
        }
        Message::ToggleOutOfOrder => {
            state.out_of_order = !state.out_of_order;
            operation::focus(USERNAME_FIELD_ID)
        }
        Message::Tick => {
            let mut tasks: Vec<Task<Message>> = Vec::new();
            let now = ZonedDateTime::now();

            // set clock time value
            state.time = now.clone();

            // clear data after timeout
            if (now.timestamp() - state.last_modify_time).as_secs() > LOGIN_TIMEOUT {
                state.username.clear();
                state.password.clear();
                state.error_text.clear();
                state.last_modify_time = now.timestamp();
                state.password_visible = false;
                tasks.push(operation::focus(USERNAME_FIELD_ID));
            };

            // run every 5 seconds
            if (now.second() % 5) == 0 {
                // check network online state
                tasks.push(Task::future(check_network_status()));
            }

            Task::batch(tasks)
        }
        Message::NetworkReachable => {
            state.network_error_text = String::new();
            Task::none()
        }
        Message::NetworkUnreachable(reason) => {
            state.network_error_text = reason;
            Task::none()
        }
        Message::TogglePasswordVisible => {
            state.password_visible = !state.password_visible;
            Task::none()
        }
        Message::OpenRegistration => {
            println!("open registration");
            Task::none()
        }
    }
}

fn subscription(_state: &State) -> Subscription<Message> {
    Subscription::batch(vec![
        iced::event::listen_with(|event, _status, _window| match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => match key {
                Key::Named(key::Named::Tab) => {
                    if modifiers.shift() {
                        Some(Message::FocusPrevious)
                    } else {
                        Some(Message::FocusNext)
                    }
                }
                Key::Named(key::Named::Enter) => Some(Message::Login),
                Key::Character(c)
                    if (c == "o" || c == "O") && modifiers.shift() && modifiers.control() =>
                {
                    Some(Message::ToggleOutOfOrder)
                }
                _ => None,
            },
            Event::Keyboard(keyboard::Event::KeyReleased { key, .. }) => match key {
                Key::Named(key::Named::CapsLock) => Some(Message::CheckCapsLock),
                _ => None,
            },
            Event::Window(window::Event::Focused) => Some(Message::CheckCapsLock),
            _ => None,
        }),
        iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick),
    ])
}

fn boot() -> (State, Task<Message>) {
    let args = Args::parse();

    let sessions_path = Path::new(&args.sessions_dir);
    let sessions = sessions::get_desktop_sessions(sessions_path);
    let default_session_arg = args.default_session;

    let default_session = sessions
        .iter()
        .find(|item| item.id == default_session_arg)
        .cloned()
        .unwrap_or_else(|| Default::default());

    let caps_lock_state = is_caps_lock_on();

    let current_time = ZonedDateTime::now();

    println!("{:?}", sessions);

    (
        State {
            sessions: sessions.clone(),
            selected_session: default_session.clone(),
            caps_lock_enabled: caps_lock_state,
            time: current_time.clone(),
            last_modify_time: current_time.timestamp(),
            ..Default::default()
        },
        operation::focus(USERNAME_FIELD_ID),
    )
}

pub fn main() -> iced::Result {
    iced::application(boot, update, view)
        .title("OCF Greeter")
        .subscription(subscription)
        .theme(Theme::custom(String::from("OCF Theme"), OCF_THEME))
        .default_font(FONT_OCF)
        .window(window::Settings {
            decorations: WINDOW_DECORATIONS_ENABLED,
            ..Default::default()
        })
        .run()
}
