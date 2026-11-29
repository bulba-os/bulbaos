#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(usize)]
pub enum Language {
    #[default]
    English,
    Russian,
    German,
    French,
    Spanish,
}

impl Language {
    pub const ALL: [Self; 5] = [
        Self::English,
        Self::Russian,
        Self::German,
        Self::French,
        Self::Spanish,
    ];

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    pub fn from_system_locale() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|name| {
                std::env::var(name)
                    .ok()
                    .filter(|value| !value.trim().is_empty())
            })
            .and_then(|locale| Self::from_locale(&locale))
            .unwrap_or_default()
    }

    pub fn from_locale(locale: &str) -> Option<Self> {
        let code = locale
            .split(['_', '.', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        Self::from_code(&code)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
        }
    }

    pub fn locale(self) -> &'static str {
        match self {
            Self::English => "en_US.UTF-8",
            Self::Russian => "ru_RU.UTF-8",
            Self::German => "de_DE.UTF-8",
            Self::French => "fr_FR.UTF-8",
            Self::Spanish => "es_ES.UTF-8",
        }
    }

    pub fn native_name(self) -> &'static str {
        self.text(match self {
            Self::English => Key::NativeEnglish,
            Self::Russian => Key::NativeRussian,
            Self::German => Key::NativeGerman,
            Self::French => Key::NativeFrench,
            Self::Spanish => Key::NativeSpanish,
        })
    }
}

macro_rules! translations {
    ($(
        $key:ident => {
            English => $english:literal,
            Russian => $russian:literal,
            German => $german:literal,
            French => $french:literal,
            Spanish => $spanish:literal $(,)?
        },
    )*) => {
        #[derive(Clone, Copy, Debug)]
        pub enum Key {
            $( $key, )*
        }

        impl Language {
            pub fn text(self, key: Key) -> &'static str {
                match (self, key) {
                    $(
                        (Language::English, Key::$key) => $english,
                        (Language::Russian, Key::$key) => $russian,
                        (Language::German, Key::$key) => $german,
                        (Language::French, Key::$key) => $french,
                        (Language::Spanish, Key::$key) => $spanish,
                    )*
                }
            }

            pub fn format(self, key: Key, args: &[&dyn std::fmt::Display]) -> String {
                let mut args = args.iter();
                let mut parts = self.text(key).split("{}");
                let mut text = parts.next().unwrap_or_default().to_string();
                let mut missing = false;
                for part in parts {
                    if let Some(arg) = args.next() {
                        text.push_str(&arg.to_string());
                    } else {
                        missing = true;
                        text.push_str("{}");
                    }
                    text.push_str(part);
                }
                debug_assert!(!missing, "unfilled translation placeholder");
                text
            }
        }

        #[cfg(test)]
        impl Key {
            const ALL: &'static [Self] = &[
                $( Self::$key ),*
            ];
        }
    };
}

translations! {
    NativeEnglish => { English => "English", Russian => "English", German => "Englisch", French => "Anglais", Spanish => "Inglés" },
    NativeRussian => { English => "Russian", Russian => "Русский", German => "Russisch", French => "Russe", Spanish => "Ruso" },
    NativeGerman => { English => "German", Russian => "Deutsch", German => "Deutsch", French => "Allemand", Spanish => "Alemán" },
    NativeFrench => { English => "French", Russian => "Français", German => "Französisch", French => "Français", Spanish => "Francés" },
    NativeSpanish => { English => "Spanish", Russian => "Español", German => "Spanisch", French => "Espagnol", Spanish => "Español" },
    WindowTitle => {
        English => "Welcome to BulbaOS",
        Russian => "Добро пожаловать в BulbaOS",
        German => "Willkommen bei BulbaOS",
        French => "Bienvenue dans BulbaOS",
        Spanish => "Te damos la bienvenida a BulbaOS",
    },
    Ok => { English => "OK", Russian => "ОК", German => "OK", French => "OK", Spanish => "Aceptar" },
    Continue => { English => "Continue", Russian => "Продолжить", German => "Weiter", French => "Continuer", Spanish => "Continuar" },
    Skip => { English => "Skip", Russian => "Пропустить", German => "Überspringen", French => "Ignorer", Spanish => "Omitir" },
    Cancel => { English => "Cancel", Russian => "Отмена", German => "Abbrechen", French => "Annuler", Spanish => "Cancelar" },
    Connect => { English => "Connect", Russian => "Подключиться", German => "Verbinden", French => "Se connecter", Spanish => "Conectar" },
    Finish => { English => "Finish", Russian => "Завершить", German => "Fertig stellen", French => "Terminer", Spanish => "Finalizar" },
    Welcome => {
        English => "Welcome",
        Russian => "Добро пожаловать",
        German => "Willkommen",
        French => "Bienvenue",
        Spanish => "Bienvenido",
    },
    WelcomeDescription => {
        English => "Choose your language, timezone and keyboard. You can change them later.",
        Russian => "Выберите язык, часовой пояс и раскладку клавиатуры. Их можно изменить позже.",
        German => "Wählen Sie Ihre Sprache, Zeitzone und Tastaturbelegung. Sie können dies später ändern.",
        French => "Choisissez votre langue, votre fuseau horaire et votre disposition de clavier. Vous pourrez les modifier plus tard.",
        Spanish => "Elige el idioma, la zona horaria y la distribución del teclado. Puedes cambiarlos más adelante.",
    },
    RegionAndLanguage => { English => "Region and language", Russian => "Регион и язык", German => "Region und Sprache", French => "Région et langue", Spanish => "Región e idioma" },
    RegionDescription => {
        English => "You can change these later in Settings.",
        Russian => "Эти параметры можно изменить позже в настройках.",
        German => "Sie können diese Einstellungen später in den Einstellungen ändern.",
        French => "Vous pourrez modifier ces paramètres plus tard dans les paramètres.",
        Spanish => "Puedes cambiar estos ajustes más tarde en Configuración.",
    },
    Language => { English => "Language", Russian => "Язык", German => "Sprache", French => "Langue", Spanish => "Idioma" },
    LanguageSubtitle => {
        English => "Choose your preferred language.",
        Russian => "Выберите предпочитаемый язык.",
        German => "Wählen Sie Ihre bevorzugte Sprache.",
        French => "Choisissez votre langue préférée.",
        Spanish => "Elige tu idioma preferido.",
    },
    Timezone => { English => "Timezone", Russian => "Часовой пояс", German => "Zeitzone", French => "Fuseau horaire", Spanish => "Zona horaria" },
    Keyboard => { English => "Keyboard", Russian => "Клавиатура", German => "Tastatur", French => "Clavier", Spanish => "Teclado" },
    KeyboardDescription => {
        English => "You can change the layout later in system settings.",
        Russian => "Раскладку можно изменить позже в системных настройках.",
        German => "Sie können die Belegung später in den Systemeinstellungen ändern.",
        French => "Vous pourrez modifier la disposition plus tard dans les paramètres système.",
        Spanish => "Puedes cambiar la distribución más tarde en la configuración del sistema.",
    },
    KeyboardGroupDescription => {
        English => "Choose the layout for the console and desktop.",
        Russian => "Выберите раскладку для консоли и рабочего стола.",
        German => "Wählen Sie die Belegung für Konsole und Desktop.",
        French => "Choisissez la disposition pour la console et le bureau.",
        Spanish => "Elige la distribución para la consola y el escritorio.",
    },
    Layout => { English => "Layout", Russian => "Раскладка", German => "Belegung", French => "Disposition", Spanish => "Distribución" },
    LayoutRussian => { English => "Russian", Russian => "Русская", German => "Russisch", French => "Russe", Spanish => "Rusa" },
    LayoutGerman => { English => "German", Russian => "Немецкая", German => "Deutsch", French => "Allemande", Spanish => "Alemana" },
    LayoutFrench => { English => "French", Russian => "Французская", German => "Französisch", French => "Française", Spanish => "Francesa" },
    LayoutSpanish => { English => "Spanish", Russian => "Испанская", German => "Spanisch", French => "Espagnole", Spanish => "Española" },
    Network => { English => "Network", Russian => "Сеть", German => "Netzwerk", French => "Réseau", Spanish => "Red" },
    NetworkDescription => {
        English => "Connect to Wi-Fi now, or skip and configure networking later.",
        Russian => "Подключитесь к Wi-Fi сейчас или пропустите этот шаг и настройте сеть позже.",
        German => "Stellen Sie jetzt eine WLAN-Verbindung her oder überspringen Sie diesen Schritt und konfigurieren Sie das Netzwerk später.",
        French => "Connectez-vous au Wi-Fi maintenant ou ignorez cette étape pour configurer le réseau plus tard.",
        Spanish => "Conéctate al Wi-Fi ahora u omite este paso y configura la red más adelante.",
    },
    Wifi => { English => "Wi-Fi", Russian => "Wi-Fi", German => "WLAN", French => "Wi-Fi", Spanish => "Wi-Fi" },
    WifiSubtitle => {
        English => "Enable or disable the NetworkManager Wi-Fi radio",
        Russian => "Включить или отключить радио Wi-Fi NetworkManager",
        German => "Aktivieren oder deaktivieren Sie das WLAN-Funkmodul von NetworkManager",
        French => "Activer ou désactiver la radio Wi-Fi de NetworkManager",
        Spanish => "Activa o desactiva la radio Wi-Fi de NetworkManager",
    },
    AvailableNetworks => { English => "Available networks", Russian => "Доступные сети", German => "Verfügbare Netzwerke", French => "Réseaux disponibles", Spanish => "Redes disponibles" },
    ScanAgain => { English => "Scan again", Russian => "Сканировать снова", German => "Erneut suchen", French => "Rechercher à nouveau", Spanish => "Buscar de nuevo" },
    CheckingRadio => {
        English => "Checking Wi-Fi radio…",
        Russian => "Проверка радио Wi-Fi…",
        German => "WLAN-Funkmodul wird überprüft…",
        French => "Vérification de la radio Wi-Fi…",
        Spanish => "Comprobando la radio Wi-Fi…",
    },
    WifiDisabled => {
        English => "Wi-Fi is disabled. Turn it on or choose Skip.",
        Russian => "Wi-Fi отключён. Включите его или выберите «Пропустить».",
        German => "WLAN ist deaktiviert. Aktivieren Sie es oder wählen Sie „Überspringen“.",
        French => "Le Wi-Fi est désactivé. Activez-le ou choisissez « Ignorer ».",
        Spanish => "El Wi-Fi está desactivado. Actívalo o elige «Omitir».",
    },
    RadioChangeFailed => {
        English => "The Wi-Fi radio could not be changed.",
        Russian => "Не удалось изменить радио Wi-Fi.",
        German => "Das WLAN-Funkmodul konnte nicht geändert werden.",
        French => "Impossible de modifier la radio Wi-Fi.",
        Spanish => "No se pudo cambiar la radio Wi-Fi.",
    },
    WifiUnavailable => { English => "Wi-Fi is unavailable.", Russian => "Wi-Fi недоступен.", German => "WLAN ist nicht verfügbar.", French => "Le Wi-Fi est indisponible.", Spanish => "El Wi-Fi no está disponible." },
    RadioStateFailed => {
        English => "Could not read the Wi-Fi radio state.",
        Russian => "Не удалось прочитать состояние радио Wi-Fi.",
        German => "Der Status des WLAN-Funkmoduls konnte nicht gelesen werden.",
        French => "Impossible de lire l’état de la radio Wi-Fi.",
        Spanish => "No se pudo leer el estado de la radio Wi-Fi.",
    },
    Scanning => {
        English => "Scanning for Wi-Fi networks…",
        Russian => "Поиск сетей Wi-Fi…",
        German => "Suche nach WLAN-Netzwerken…",
        French => "Recherche de réseaux Wi-Fi…",
        Spanish => "Buscando redes Wi-Fi…",
    },
    NoNetworks => { English => "No Wi-Fi networks found.", Russian => "Сети Wi-Fi не найдены.", German => "Keine WLAN-Netzwerke gefunden.", French => "Aucun réseau Wi-Fi trouvé.", Spanish => "No se encontraron redes Wi-Fi." },
    SelectNetwork => {
        English => "Select a network to connect.",
        Russian => "Выберите сеть для подключения.",
        German => "Wählen Sie ein Netzwerk zum Verbinden.",
        French => "Sélectionnez un réseau auquel vous connecter.",
        Spanish => "Selecciona una red para conectarte.",
    },
    ScanFailed => {
        English => "Could not scan for Wi-Fi networks.",
        Russian => "Не удалось найти сети Wi-Fi.",
        German => "Die Suche nach WLAN-Netzwerken ist fehlgeschlagen.",
        French => "Impossible de rechercher des réseaux Wi-Fi.",
        Spanish => "No se pudieron buscar redes Wi-Fi.",
    },
    Signal => { English => "{}% signal", Russian => "{}% сигнала", German => "{} % Signalstärke", French => "{} % de signal", Spanish => "{} % de señal" },
    WifiPasswordPlaceholder => { English => "Wi-Fi password", Russian => "Пароль Wi-Fi", German => "WLAN-Passwort", French => "Mot de passe Wi-Fi", Spanish => "Contraseña del Wi-Fi" },
    ConnectWifiTitle => { English => "Connect to Wi-Fi", Russian => "Подключение к Wi-Fi", German => "Mit WLAN verbinden", French => "Connexion au Wi-Fi", Spanish => "Conexión al Wi-Fi" },
    WifiPasswordBody => {
        English => "Enter the password for “{}”.",
        Russian => "Введите пароль для «{}».",
        German => "Geben Sie das Passwort für „{}“ ein.",
        French => "Saisissez le mot de passe de « {} ».",
        Spanish => "Introduce la contraseña de «{}».",
    },
    ConnectingTo => { English => "Connecting to {}…", Russian => "Подключение к {}…", German => "Verbindung mit {} wird hergestellt…", French => "Connexion à {}…", Spanish => "Conectando a {}…" },
    ConnectedTo => { English => "Connected to {}.", Russian => "Подключено к {}.", German => "Verbunden mit {}.", French => "Connecté à {}.", Spanish => "Conectado a {}." },
    ConnectFailed => {
        English => "Could not connect to {}.",
        Russian => "Не удалось подключиться к {}.",
        German => "Verbindung mit {} konnte nicht hergestellt werden.",
        French => "Impossible de se connecter à {}.",
        Spanish => "No se pudo conectar a {}.",
    },
    WifiRadioError => { English => "Wi-Fi radio error", Russian => "Ошибка радио Wi-Fi", German => "Fehler beim WLAN-Funkmodul", French => "Erreur de la radio Wi-Fi", Spanish => "Error de radio Wi-Fi" },
    WifiError => { English => "Wi-Fi error", Russian => "Ошибка Wi-Fi", German => "WLAN-Fehler", French => "Erreur Wi-Fi", Spanish => "Error de Wi-Fi" },
    WifiScanError => { English => "Wi-Fi scan error", Russian => "Ошибка сканирования Wi-Fi", German => "Fehler bei der WLAN-Suche", French => "Erreur de recherche Wi-Fi", Spanish => "Error de búsqueda Wi-Fi" },
    WifiConnectionError => { English => "Wi-Fi connection error", Russian => "Ошибка подключения Wi-Fi", German => "Fehler bei der WLAN-Verbindung", French => "Erreur de connexion Wi-Fi", Spanish => "Error de conexión Wi-Fi" },
    UnexpectedRadioOutput => {
        English => "Unexpected `nmcli radio wifi` output: {}",
        Russian => "Неожиданный вывод `nmcli radio wifi`: {}",
        German => "Unerwartete Ausgabe von `nmcli radio wifi`: {}",
        French => "Sortie inattendue de `nmcli radio wifi` : {}",
        Spanish => "Salida inesperada de `nmcli radio wifi`: {}",
    },
    Account => { English => "Account", Russian => "Учётная запись", German => "Konto", French => "Compte", Spanish => "Cuenta" },
    AccountGroupDescription => {
        English => "Your account is created securely after you continue.",
        Russian => "Ваша учётная запись будет создана безопасно после продолжения.",
        German => "Ihr Konto wird nach dem Fortfahren sicher erstellt.",
        French => "Votre compte sera créé en toute sécurité après avoir continué.",
        Spanish => "Tu cuenta se creará de forma segura cuando continúes.",
    },
    FullName => { English => "Full name", Russian => "Полное имя", German => "Vollständiger Name", French => "Nom complet", Spanish => "Nombre completo" },
    Username => { English => "Username", Russian => "Имя пользователя", German => "Benutzername", French => "Nom d’utilisateur", Spanish => "Nombre de usuario" },
    Password => { English => "Password", Russian => "Пароль", German => "Passwort", French => "Mot de passe", Spanish => "Contraseña" },
    ConfirmPassword => { English => "Confirm password", Russian => "Подтвердите пароль", German => "Passwort bestätigen", French => "Confirmer le mot de passe", Spanish => "Confirmar contraseña" },
    CreateAccount => { English => "Create account", Russian => "Создать учётную запись", German => "Konto erstellen", French => "Créer le compte", Spanish => "Crear cuenta" },
    AccountDescription => {
        English => "Use this account to sign in to BulbaOS.",
        Russian => "Используйте эту учётную запись для входа в BulbaOS.",
        German => "Verwenden Sie dieses Konto, um sich bei BulbaOS anzumelden.",
        French => "Utilisez ce compte pour vous connecter à BulbaOS.",
        Spanish => "Usa esta cuenta para iniciar sesión en BulbaOS.",
    },
    ValidationFullNameRequired => { English => "Enter your full name.", Russian => "Введите полное имя.", German => "Geben Sie Ihren vollständigen Namen ein.", French => "Saisissez votre nom complet.", Spanish => "Introduce tu nombre completo." },
    ValidationFullNameInvalid => {
        English => "Full name must be 1–128 bytes without colons or control characters.",
        Russian => "Полное имя должно содержать 1–128 байтов без двоеточий и управляющих символов.",
        German => "Der vollständige Name muss 1–128 Byte lang sein und darf keine Doppelpunkte oder Steuerzeichen enthalten.",
        French => "Le nom complet doit contenir de 1 à 128 octets, sans deux-points ni caractères de contrôle.",
        Spanish => "El nombre completo debe tener de 1 a 128 bytes, sin dos puntos ni caracteres de control.",
    },
    ValidationUsernameInvalid => {
        English => "Username must be 1–32 characters: lowercase letters, digits, _ or -, starting with a lowercase letter or _.",
        Russian => "Имя пользователя должно содержать 1–32 символа: строчные латинские буквы, цифры, _ или -, начинаться со строчной латинской буквы или _.",
        German => "Der Benutzername muss 1–32 Zeichen lang sein: Kleinbuchstaben, Ziffern, _ oder -, und mit einem Kleinbuchstaben oder _ beginnen.",
        French => "Le nom d’utilisateur doit contenir de 1 à 32 caractères : lettres minuscules, chiffres, _ ou -, et commencer par une lettre minuscule ou _.",
        Spanish => "El nombre de usuario debe tener de 1 a 32 caracteres: letras minúsculas, dígitos, _ o -, y empezar por una letra minúscula o _.",
    },
    ValidationPasswordInvalid => {
        English => "Password must be 8–128 bytes without colons or control characters.",
        Russian => "Пароль должен содержать 8–128 байтов без двоеточий и управляющих символов.",
        German => "Das Passwort muss 8–128 Byte lang sein und darf keine Doppelpunkte oder Steuerzeichen enthalten.",
        French => "Le mot de passe doit contenir de 8 à 128 octets, sans deux-points ni caractères de contrôle.",
        Spanish => "La contraseña debe tener de 8 a 128 bytes, sin dos puntos ni caracteres de control.",
    },
    ValidationPasswordMismatch => { English => "The passwords do not match.", Russian => "Пароли не совпадают.", German => "Die Passwörter stimmen nicht überein.", French => "Les mots de passe ne correspondent pas.", Spanish => "Las contraseñas no coinciden." },
    ApplyingSettings => {
        English => "Applying the account and system settings…",
        Russian => "Применение учётной записи и системных настроек…",
        German => "Konto und Systemeinstellungen werden angewendet…",
        French => "Application du compte et des paramètres système…",
        Spanish => "Aplicando la cuenta y la configuración del sistema…",
    },
    SetupApplied => { English => "Setup applied.", Russian => "Настройки применены.", German => "Einstellungen angewendet.", French => "Paramètres appliqués.", Spanish => "Configuración aplicada." },
    SetupFailedStatus => {
        English => "Setup failed. Review the error and try again.",
        Russian => "Не удалось выполнить настройку. Проверьте ошибку и повторите попытку.",
        German => "Einrichtung fehlgeschlagen. Prüfen Sie den Fehler und versuchen Sie es erneut.",
        French => "La configuration a échoué. Vérifiez l’erreur et réessayez.",
        Spanish => "La configuración falló. Revisa el error e inténtalo de nuevo.",
    },
    SetupHelperFailed => { English => "Setup helper failed", Russian => "Сбой помощника настройки", German => "Einrichtungshelfer fehlgeschlagen", French => "Échec de l’assistant de configuration", Spanish => "Falló el ayudante de configuración" },
    FinishDescription => {
        English => "BulbaOS setup is ready to complete.",
        Russian => "Настройка BulbaOS готова к завершению.",
        German => "Die BulbaOS-Einrichtung kann abgeschlossen werden.",
        French => "La configuration de BulbaOS est prête à être terminée.",
        Spanish => "La configuración de BulbaOS está lista para finalizar.",
    },
    FinishSummary => {
        English => "Your account and settings are ready. Finish will start the BulbaOS desktop.",
        Russian => "Ваша учётная запись и настройки готовы. Кнопка «Завершить» запустит рабочий стол BulbaOS.",
        German => "Ihr Konto und Ihre Einstellungen sind bereit. „Fertig stellen“ startet den BulbaOS-Desktop.",
        French => "Votre compte et vos paramètres sont prêts. « Terminer » démarrera le bureau BulbaOS.",
        Spanish => "Tu cuenta y la configuración están listas. «Finalizar» iniciará el escritorio de BulbaOS.",
    },
    SetupNotCompleted => { English => "Setup has not completed.", Russian => "Настройка не завершена.", German => "Die Einrichtung ist nicht abgeschlossen.", French => "La configuration n’est pas terminée.", Spanish => "La configuración no ha finalizado." },
    CouldNotFinish => { English => "Could not finish setup", Russian => "Не удалось завершить настройку", German => "Einrichtung konnte nicht abgeschlossen werden", French => "Impossible de terminer la configuration", Spanish => "No se pudo finalizar la configuración" },
    CompletionMarkerMissing => {
        English => "The setup helper has not written its completion marker.",
        Russian => "Помощник настройки не создал маркер завершения.",
        German => "Der Einrichtungshelfer hat die Abschlussmarkierung nicht geschrieben.",
        French => "L’assistant de configuration n’a pas écrit son marqueur de fin.",
        Spanish => "El ayudante de configuración no escribió el marcador de finalización.",
    },
    OnboardingComplete => { English => "Onboarding complete.", Russian => "Настройка завершена.", German => "Einrichtung abgeschlossen.", French => "Configuration terminée.", Spanish => "Configuración completada." },
    TimezoneInvalid => {
        English => "Enter a valid timezone, for example Europe/Moscow or Etc/UTC.",
        Russian => "Введите корректный часовой пояс, например Europe/Moscow или Etc/UTC.",
        German => "Geben Sie eine gültige Zeitzone ein, zum Beispiel Europe/Moscow oder Etc/UTC.",
        French => "Saisissez un fuseau horaire valide, par exemple Europe/Moscow ou Etc/UTC.",
        Spanish => "Introduce una zona horaria válida, por ejemplo Europe/Moscow o Etc/UTC.",
    },
    TimezoneReadFailed => {
        English => "Could not read /usr/share/zoneinfo: {}",
        Russian => "Не удалось прочитать /usr/share/zoneinfo: {}",
        German => "/usr/share/zoneinfo konnte nicht gelesen werden: {}",
        French => "Impossible de lire /usr/share/zoneinfo : {}",
        Spanish => "No se pudo leer /usr/share/zoneinfo: {}",
    },
    TimezoneUnknown => { English => "Unknown timezone.", Russian => "Неизвестный часовой пояс.", German => "Unbekannte Zeitzone.", French => "Fuseau horaire inconnu.", Spanish => "Zona horaria desconocida." },
    CouldNotRun => {
        English => "Could not run {}: {}",
        Russian => "Не удалось запустить {}: {}",
        German => "{} konnte nicht ausgeführt werden: {}",
        French => "Impossible d’exécuter {} : {}",
        Spanish => "No se pudo ejecutar {}: {}",
    },
    CouldNotSendInput => {
        English => "Could not send input to {}: {}",
        Russian => "Не удалось отправить ввод в {}: {}",
        German => "Eingabe an {} konnte nicht gesendet werden: {}",
        French => "Impossible d’envoyer l’entrée à {} : {}",
        Spanish => "No se pudo enviar la entrada a {}: {}",
    },
    CouldNotWait => {
        English => "Could not wait for {}: {}",
        Russian => "Не удалось дождаться {}: {}",
        German => "Auf {} konnte nicht gewartet werden: {}",
        French => "Impossible d’attendre {} : {}",
        Spanish => "No se pudo esperar a {}: {}",
    },
    NoDiagnosticOutput => { English => "no diagnostic output", Russian => "нет диагностического вывода", German => "keine Diagnoseausgabe", French => "aucune sortie de diagnostic", Spanish => "sin salida de diagnóstico" },
    CommandFailed => {
        English => "{} {} exited with {}: {}",
        Russian => "{} {} завершился с {}: {}",
        German => "{} {} wurde mit {} beendet: {}",
        French => "{} {} s’est terminé avec {} : {}",
        Spanish => "{} {} terminó con {}: {}",
    },
    ExitStatus => { English => "exit status: {}", Russian => "код завершения: {}", German => "Exit-Status: {}", French => "code de sortie : {}", Spanish => "código de salida: {}" },
    TerminatedBySignal => { English => "terminated by signal", Russian => "завершён сигналом", German => "durch Signal beendet", French => "terminé par un signal", Spanish => "terminado por una señal" },
    SubmissionLockUnavailable => {
        English => "The setup submission lock is unavailable.",
        Russian => "Блокировка отправки настроек недоступна.",
        German => "Die Sperre für die Einrichtung ist nicht verfügbar.",
        French => "Le verrou de soumission de la configuration est indisponible.",
        Spanish => "El bloqueo de envío de la configuración no está disponible.",
    },
    SetupAlreadyCompleted => { English => "Setup has already completed.", Russian => "Настройка уже завершена.", German => "Die Einrichtung ist bereits abgeschlossen.", French => "La configuration est déjà terminée.", Spanish => "La configuración ya ha finalizado." },
    CouldNotWriteRequest => {
        English => "Could not write setup request to {}: {}",
        Russian => "Не удалось записать запрос настройки в {}: {}",
        German => "Die Einrichtungsanfrage konnte nicht nach {} geschrieben werden: {}",
        French => "Impossible d’écrire la requête de configuration dans {} : {}",
        Spanish => "No se pudo escribir la solicitud de configuración en {}: {}",
    },
    SetupServiceStartFailed => {
        English => "The setup service could not start: {}",
        Russian => "Не удалось запустить службу настройки: {}",
        German => "Der Einrichtungsdienst konnte nicht gestartet werden: {}",
        French => "Le service de configuration n’a pas pu démarrer : {}",
        Spanish => "No se pudo iniciar el servicio de configuración: {}",
    },
    MissingActiveState => { English => "systemctl did not report ActiveState.", Russian => "systemctl не сообщил ActiveState.", German => "systemctl hat ActiveState nicht gemeldet.", French => "systemctl n’a pas indiqué ActiveState.", Spanish => "systemctl no informó ActiveState." },
    UnitFailure => {
        English => "unit is {} with result {}",
        Russian => "устройство находится в состоянии {} с результатом {}",
        German => "Unit ist {} mit Ergebnis {}",
        French => "l’unité est {} avec le résultat {}",
        Spanish => "la unidad está {} con resultado {}",
    },
    UnitConditionsNotMet => { English => "unit conditions were not met", Russian => "условия службы не выполнены", German => "Unit-Bedingungen wurden nicht erfüllt", French => "les conditions de l’unité n’ont pas été remplies", Spanish => "no se cumplieron las condiciones de la unidad" },
    HelperError => {
        English => " Helper error: {}.",
        Russian => " Ошибка помощника: {}.",
        German => " Helferfehler: {}.",
        French => " Erreur de l’assistant : {}.",
        Spanish => " Error del ayudante: {}.",
    },
    NoStatusOutput => { English => "no status output", Russian => "нет вывода статуса", German => "keine Statusausgabe", French => "aucune sortie d’état", Spanish => "sin salida de estado" },
    SetupHelperDidNotComplete => {
        English => "The setup helper did not complete: {}.{} {}",
        Russian => "Помощник настройки не завершил работу: {}.{} {}",
        German => "Der Einrichtungshelfer wurde nicht abgeschlossen: {}.{} {}",
        French => "L’assistant de configuration ne s’est pas terminé : {}.{} {}",
        Spanish => "El ayudante de configuración no finalizó: {}.{} {}",
    },
    RequestInvalid => {
        English => "setup request must be a regular file of at most 64 KiB",
        Russian => "запрос настройки должен быть обычным файлом размером не более 64 КиБ",
        German => "Die Einrichtungsanfrage muss eine reguläre Datei mit höchstens 64 KiB sein.",
        French => "La requête de configuration doit être un fichier ordinaire d’au plus 64 Kio.",
        Spanish => "La solicitud de configuración debe ser un archivo normal de como máximo 64 KiB.",
    },
    CouldNotRemoveRequest => {
        English => "could not remove setup request {}: {}",
        Russian => "не удалось удалить запрос настройки {}: {}",
        German => "Die Einrichtungsanfrage {} konnte nicht entfernt werden: {}",
        French => "Impossible de supprimer la requête de configuration {} : {}",
        Spanish => "No se pudo eliminar la solicitud de configuración {}: {}",
    },
    MissingAccount => { English => "missing account", Russian => "отсутствует учётная запись", German => "Konto fehlt", French => "Compte manquant", Spanish => "Falta la cuenta" },
    MissingUsername => { English => "missing account.username", Russian => "отсутствует account.username", German => "account.username fehlt", French => "account.username est manquant", Spanish => "Falta account.username" },
    MissingPassword => { English => "missing account.password", Russian => "отсутствует account.password", German => "account.password fehlt", French => "account.password est manquant", Spanish => "Falta account.password" },
    MissingFullName => { English => "missing account.full_name", Russian => "отсутствует account.full_name", German => "account.full_name fehlt", French => "account.full_name est manquant", Spanish => "Falta account.full_name" },
    InvalidHostname => { English => "invalid hostname", Russian => "недопустимое имя хоста", German => "ungültiger Hostname", French => "nom d’hôte invalide", Spanish => "nombre de host no válido" },
    UnsupportedLanguage => { English => "unsupported language", Russian => "неподдерживаемый язык", German => "nicht unterstützte Sprache", French => "langue non prise en charge", Spanish => "idioma no compatible" },
    InvalidUsername => { English => "invalid username", Russian => "недопустимое имя пользователя", German => "ungültiger Benutzername", French => "nom d’utilisateur invalide", Spanish => "nombre de usuario no válido" },
    InvalidFullName => { English => "invalid full name", Russian => "недопустимое полное имя", German => "ungültiger vollständiger Name", French => "nom complet invalide", Spanish => "nombre completo no válido" },
    UnsupportedKeymap => { English => "unsupported keymap", Russian => "неподдерживаемая раскладка клавиатуры", German => "nicht unterstützte Tastaturbelegung", French => "disposition de clavier non prise en charge", Spanish => "distribución de teclado no compatible" },
    UsernameExists => { English => "username already exists", Russian => "имя пользователя уже существует", German => "Der Benutzername existiert bereits", French => "Le nom d’utilisateur existe déjà", Spanish => "El nombre de usuario ya existe" },
    UsernameGroupConflict => {
        English => "username conflicts with an existing group",
        Russian => "имя пользователя конфликтует с существующей группой",
        German => "Der Benutzername kollidiert mit einer vorhandenen Gruppe",
        French => "Le nom d’utilisateur est en conflit avec un groupe existant",
        Spanish => "El nombre de usuario entra en conflicto con un grupo existente",
    },
    ChpasswdStdin => {
        English => "chpasswd stdin",
        Russian => "стандартный ввод chpasswd недоступен",
        German => "Der Standardeingabekanal von chpasswd konnte nicht geöffnet werden.",
        French => "Impossible d’ouvrir l’entrée standard de chpasswd.",
        Spanish => "No se pudo abrir la entrada estándar de chpasswd.",
    },
    CouldNotSendPassword => {
        English => "could not send password to chpasswd: {}",
        Russian => "не удалось отправить пароль в chpasswd: {}",
        German => "Das Passwort konnte nicht an chpasswd gesendet werden: {}",
        French => "Impossible d’envoyer le mot de passe à chpasswd : {}",
        Spanish => "No se pudo enviar la contraseña a chpasswd: {}",
    },
    ChpasswdFailed => {
        English => "chpasswd exited with {}: {}",
        Russian => "chpasswd завершился с {}: {}",
        German => "chpasswd wurde mit {} beendet: {}",
        French => "chpasswd s’est terminé avec {} : {}",
        Spanish => "chpasswd terminó con {}: {}",
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_covers_every_key() {
        for &key in Key::ALL {
            let placeholders = Language::English.text(key).matches("{}").count();
            let args = (0..placeholders)
                .map(|_| &"x" as &dyn std::fmt::Display)
                .collect::<Vec<_>>();
            for language in Language::ALL {
                let text = language.text(key);
                assert!(
                    !text.is_empty(),
                    "missing {:?} translation for {key:?}",
                    language.code()
                );
                assert_eq!(
                    text.matches("{}").count(),
                    placeholders,
                    "placeholder mismatch for {:?} translation of {key:?}",
                    language.code()
                );
                assert!(!language.format(key, &args).contains("{}"));
            }
        }
    }

    #[test]
    fn formatting_preserves_placeholders_inside_arguments() {
        assert_eq!(
            Language::English.format(Key::WifiPasswordBody, &[&"{}"]),
            "Enter the password for “{}”."
        );
    }

    #[test]
    fn system_locales_and_native_names_match() {
        for (locale, language, name) in [
            ("en_US.UTF-8", Language::English, "English"),
            ("ru_RU.UTF-8", Language::Russian, "Русский"),
            ("de_DE.UTF-8", Language::German, "Deutsch"),
            ("fr_FR.UTF-8", Language::French, "Français"),
            ("es_ES.UTF-8", Language::Spanish, "Español"),
        ] {
            assert_eq!(Language::from_locale(locale), Some(language));
            assert_eq!(language.locale(), locale);
            assert_eq!(language.native_name(), name);
        }
        assert_eq!(Language::from_locale("C.UTF-8"), None);
        assert_eq!(Language::from_code("it"), None);
    }
}
