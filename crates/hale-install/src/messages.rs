//! Every sentence a person can see. An error says what did not happen, why, and what to do next.

use crate::text::{Text, sized};

macro_rules! sentences {
    ($($(#[$note:meta])* $name:ident: $tr:literal, $en:literal;)*) => {
        $($(#[$note])* #[must_use] pub fn $name() -> Text { Text::new($tr, $en) })*
        #[cfg(test)]
        fn all() -> Vec<Text> { vec![$($name()),*] }
    };
}

sentences! {
    // What is happening.
    preparing: "Disk hazırlanıyor", "Preparing the disk";
    formatting: "Disk biçimlendiriliyor", "Formatting the disk";
    encrypting: "Disk şifreleniyor", "Encrypting the disk";
    looking_up: "Sistemin son sürümü bulunuyor", "Finding the latest version of the system";
    opening: "Kurulum ortamındaki sistem açılıyor", "Opening the system on the installation medium";
    downloading: "Sistem indiriliyor ve diske yazılıyor", "Downloading the system and writing it to the disk";
    writing: "Sistem diske yazılıyor", "Writing the system to the disk";
    offline: "İnternet bağlantısı koptu, geri gelmesi bekleniyor", "The internet connection was lost, waiting for it to return";
    deploying: "Sistem yerine yerleştiriliyor", "Putting the system in its place";
    boot_loader: "Bilgisayarın açılışı hazırlanıyor", "Setting up how the computer starts";
    system_done: "Sistem diskte", "The system is on the disk";
    configuring: "Ayarların yeni sisteme yazılıyor", "Writing your settings to the new system";
    memo_fetching: "Memo’nun en yenisi aranıyor ve indiriliyor", "Looking for the newest Memo and downloading it";
    memo_kept: "Memo hazır", "Memo is ready";
    engine_fetching: "Memo’nun bu bilgisayarda düşünen parçası indiriliyor", "Downloading the part of Memo that thinks on this computer";
    engine_done: "Memo bu bilgisayarda düşünmeye hazır", "Memo is ready to think on this computer";
    engine_later: "Memo eksik parçasını ilk açılıştan sonra kendisi indirir", "Memo downloads its missing part by itself after the first start";
    apps_prepare: "Uygulamalar hazırlanıyor", "Preparing the applications";
    apps_done: "Uygulamalar kuruldu", "The applications are installed";
    apps_later: "Bazı uygulamalar kurulamadı; ilk açılıştan sonra yeniden denenecek", "Some applications could not be installed; they will be tried again after the first start";
    closing: "Disk kapatılıyor", "Closing the disk";
    disk_ready: "Disk hazır", "The disk is ready";
    configured: "Ayarların yazıldı", "Your settings are written";
    windows_locked: "Windows’un diski şifreli olduğu için Hale’nin açılış menüsüne eklenmedi. Windows’u bilgisayarın kendi açılış menüsünden başlat.", "Windows was not added to Hale’s boot menu because its disk is encrypted. Start Windows from the computer’s own boot menu.";
    finished: "Hale kuruldu. Kurulum belleğini çıkar ve bilgisayarı yeniden başlat.", "Hale is installed. Remove the installation medium and restart the computer.";

    // Why a disk cannot be used.
    disk_is_live: "Kurulum bu diskten çalışıyor.", "The installer is running from this disk.";
    disk_read_only: "Bu disk yazmaya karşı korumalı.", "This disk is write-protected.";
    disk_needs_uefi: "Bu bilgisayar şu anki ayarlarıyla bu diskten açılamaz. Bilgisayarın ayarlarında UEFI’yi aç ya da başka bir disk seç.", "With its current settings this computer cannot start from this disk. Turn on UEFI in the computer’s settings or choose another disk.";
    disk_busy: "Bu disk şu anda kullanılıyor.", "This disk is in use right now.";
    disk_twin: "Aynısından bir disk daha var, ikisi ayırt edilemiyor. Birini çıkar ve yeniden bak.", "There is another disk just like it, and nobody could tell them apart. Unplug one of them and look again.";

    // What is wrong with the plan.
    plan_unreadable: "Seçimlerin okunamadı. Kurulumu baştan başlat.", "Your choices could not be read. Start the installation again.";
    plan_version: "Bu seçimler kurulumun başka bir sürümüne ait. Kurulum ortamını yeniden indir.", "These choices belong to another version of the installer. Download the installation medium again.";
    language: "Dil seçilmedi ya da tanınmıyor.", "No language is chosen, or it is not known.";
    locale: "Bölge ayarı tanınmıyor.", "The region setting is not known.";
    timezone: "Saat dilimi bulunamadı. Listeden bir şehir seç.", "The time zone was not found. Choose a city from the list.";
    layout: "Klavye düzeni tanınmıyor. Listeden bir düzen seç.", "The keyboard layout is not known. Choose one from the list.";
    variant: "Klavyenin bu çeşidi tanınmıyor. Listeden bir çeşit seç.", "This variant of the keyboard is not known. Choose one from the list.";
    disk_mode: "Diskin nasıl kullanılacağı seçilmedi.", "How to use the disk is not chosen.";
    disk_none: "Disk seçilmedi.", "No disk is chosen.";
    disk_gone: "Seçilen disk bağlı değil. Diski bağla ya da başka bir disk seç.", "The chosen disk is not connected. Connect it or choose another one.";
    space_gone: "Seçilen boş alan artık diskte yok. Boş alanı yeniden seç.", "The chosen free space is no longer on the disk. Choose the free space again.";
    space_bios: "Başka bir sistemin yanına kurulum yalnız UEFI ile açılan bilgisayarlarda yapılabilir. Diskin tamamını kullan ya da bilgisayarı UEFI ile aç.", "Hale can only go next to another system on a computer started with UEFI. Use the whole disk, or start the computer with UEFI.";
    space_mbr: "Bu diskin bölümleri eski düzende (MBR), yanına kurulum yapılamaz. Diskin tamamını kullan ya da başka bir disk seç.", "The partitions of this disk use the old layout (MBR), so Hale cannot go next to them. Use the whole disk or choose another one.";
    apps_too_big: "Seçilen uygulamalar bu diske sığmıyor. Birkaçının işaretini kaldır.", "The chosen applications do not fit on this disk. Deselect some of them.";
    passphrase_short: "Disk parolası en az 8 karakter olmalı.", "The disk password needs at least 8 characters.";
    passphrase_letters: "Disk parolasında yalnız İngilizce harfler, rakamlar ve işaretler olabilir: açılışta sorulduğunda ç, ğ, ı, ö, ş, ü yazılamaz.", "The disk password can only have English letters, digits and symbols: other letters cannot be typed when it is asked at startup.";
    passphrase_long: "Disk parolası en çok 128 karakter olabilir.", "The disk password can have at most 128 characters.";
    user_empty: "Kullanıcı adı boş.", "The user name is empty.";
    user_letters: "Kullanıcı adı küçük bir harfle başlar ve yalnız a-z, 0-9, - ve _ içerir; ç, ğ, ı, ö, ş, ü olmaz.", "The user name starts with a small letter and only has a-z, 0-9, - and _.";
    user_long: "Kullanıcı adı en çok 31 karakter olabilir.", "The user name can have at most 31 characters.";
    full_name: "Adın en çok 100 karakter olabilir ve : içeremez.", "Your name can have at most 100 characters and no colon.";
    password_empty: "Parola boş.", "The password is empty.";
    password_short: "Parola en az 6 karakter olmalı.", "The password needs at least 6 characters.";
    password_long: "Parola en çok 256 karakter olabilir.", "The password can have at most 256 characters.";
    password_control: "Parolada satır sonu ya da görünmeyen karakter olamaz.", "The password cannot have line ends or invisible characters.";
    picture: "Seçilen profil resmi tanınmıyor.", "The chosen profile picture is not known.";
    look: "Seçilen görünüm tanınmıyor.", "The chosen look is not known.";
    hostname: "Bilgisayarın adı bir harf ya da rakamla başlar ve biter, yalnız a-z, 0-9 ve - içerir, en çok 63 karakterdir.", "The name of the computer starts and ends with a letter or digit, only has a-z, 0-9 and -, and is at most 63 characters long.";
    memo_mode: "Memo’nun nasıl çalışacağı seçilmedi.", "How Memo should work is not chosen.";
    memo_provider: "Anahtarın hangi hizmete ait olduğu seçilmedi.", "The service that the key belongs to is not chosen.";
    memo_key: "API anahtarı boş ya da içinde boşluk var. Anahtarı yeniden yapıştır.", "The API key is empty or has spaces in it. Paste it again.";
    memo_model: "Model adı tanınmıyor.", "The name of the model is not valid.";
    memo_service: "Hangi aboneliğin kullanılacağı seçilmedi.", "Which subscription to use is not chosen.";
    memo_agents: "Seçilen yardımcılardan biri tanınmıyor ya da hiçbiri seçilmedi.", "One of the chosen assistants is not known, or none is chosen.";
    memo_state: "Memo için yapılan giriş bu seçime uymuyor. Yeniden gir ya da girişi sonraya bırak.", "The sign-in for Memo does not fit this choice. Sign in again or leave it for later.";
    image_address: "Sistemin indirileceği adres geçersiz. Kurulum ortamını yeniden indir.", "The address to download the system from is not valid. Download the installation medium again.";

    // What went wrong on the way.
    not_root: "Kurulum başlatılamadı: yönetici yetkisi yok. Kurulum ortamını yeniden başlat.", "The installation could not start: it does not run as administrator. Restart the installation medium.";
    already_running: "Kurulum zaten sürüyor.", "The installation is already running.";
    medium_incomplete: "Kurulum başlamadı: kurulum ortamının bir parçası eksik. Kurulum ortamını yeniden indir.", "The installation did not start: a part of the installation medium is missing. Download the medium again.";
    disk_changed: "Disk, seçimini yaptığından beri değişti. Diski yeniden seç.", "The disk has changed since you chose it. Choose the disk again.";
    disk_write_failed: "Diske yazılamadı. Disk arızalı ya da bağlantısı gevşek olabilir; başka bir diskle dene.", "The disk could not be written. It may be broken or loosely connected; try another disk.";
    disk_encrypt_failed: "Disk şifrelenemedi.", "The disk could not be encrypted.";
    no_connection: "Sistem indirilemedi: internete ulaşılamıyor. Bağlantını denetle.", "The system could not be downloaded: the internet cannot be reached. Check your connection.";
    image_missing: "Sistem indirilemedi: sunucuda bulunamadı. Kurulum ortamını yeniden indir.", "The system could not be downloaded: the server does not have it. Download the installation medium again.";
    image_refused: "Sistem indirilemedi: sunucu izin vermedi. Kurulum ortamını yeniden indir.", "The system could not be downloaded: the server did not allow it. Download the installation medium again.";
    image_unsigned: "Sistem kurulmadı: Hale’nin imzası doğrulanamadı, indirilecek sistem değiştirilmiş olabilir. Daha sonra yeniden dene; olmazsa kurulum ortamını yeniden indir.", "The system was not installed: Hale’s signature could not be verified, so the download may have been tampered with. Try again later; if that does not help, download the installation medium again.";
    clock_wrong: "Sistem indirilemedi: bilgisayarın saati yanlış olduğu için güvenli bağlantı kurulamadı. Saati düzelt.", "The system could not be downloaded: the clock of this computer is wrong, so no secure connection could be made. Set the clock.";
    disk_full: "Sistem kurulamadı: diskte yer kalmadı. Daha büyük bir disk ya da boş alan seç.", "The system could not be installed: the disk is full. Choose a larger disk or free space.";
    system_failed: "Sistem kurulamadı.", "The system could not be installed.";
    boot_failed: "Bilgisayarın açılışı hazırlanamadı.", "How the computer starts could not be set up.";
    boot_list_failed: "Hale, bilgisayarın açılış listesine eklenemedi.", "Hale could not be added to the list of systems this computer can start.";
    configure_failed: "Ayarların yeni sisteme yazılamadı.", "Your settings could not be written to the new system.";
    close_failed: "Yazılanlar diske tam aktarılamadı. Disk arızalı olabilir; başka bir diskle dene.", "Not everything reached the disk. It may be broken; try another disk.";
    unexpected: "Kurulum beklenmedik bir yerde durdu.", "The installation stopped unexpectedly.";
    stopped: "Kurulum durduruldu.", "The installation was stopped.";

    // What that means for the disk, and what to do.
    nothing_written: "Diske hiçbir şey yazılmadı.", "Nothing was written to the disk.";
    disk_erased: "Disk silindi, üzerinde henüz açılabilir bir sistem yok. Kurulumu yeniden başlatabilirsin.", "The disk is erased and has no working system on it yet. You can start the installation again.";
    other_untouched: "Diğer sistemine dokunulmadı, boş alan geri verildi. Kurulumu yeniden başlatabilirsin.", "Your other system was not touched and the free space is free again. You can start the installation again.";
    other_untouched_leftover: "Diğer sistemine dokunulmadı, ama boş alana yazılan yarım kurulum kaldırılamadı. Bilgisayarı kurulum ortamıyla yeniden başlat.", "Your other system was not touched, but the unfinished installation could not be removed from the free space. Restart the computer with the installation medium.";
    maybe_incomplete: "Sistem diskte, ama eksik olabilir. Kurulumu yeniden başlat.", "The system is on the disk but may be incomplete. Start the installation again.";
}

#[must_use]
pub fn disk_too_small(bytes: u64, least: u64) -> Text {
    let en_least = crate::text::size(least, false);
    let tr_least = crate::text::size(least, true);
    sized(
        bytes,
        |s| format!("Bu disk çok küçük: {s}. Hale en az {tr_least} ister."),
        |s| format!("This disk is too small: {s}. Hale needs at least {en_least}."),
    )
}

#[must_use]
pub fn space_too_small(bytes: u64, least: u64) -> Text {
    let en_least = crate::text::size(least, false);
    let tr_least = crate::text::size(least, true);
    sized(
        bytes,
        |s| format!("Seçilen boş alan çok küçük: {s}. Hale en az {tr_least} ister."),
        |s| format!("The chosen free space is too small: {s}. Hale needs at least {en_least}."),
    )
}

#[must_use]
pub fn user_taken(name: &str) -> Text {
    Text::new(
        format!("“{name}” adını sistem kullanıyor. Başka bir kullanıcı adı seç."),
        format!("The system uses the name “{name}” itself. Choose another user name."),
    )
}

#[must_use]
pub fn app_unknown(id: &str) -> Text {
    let id: String = id.chars().filter(|c| !c.is_control()).take(60).collect();
    Text::new(
        format!("“{id}” bir uygulama adı değil."),
        format!("“{id}” is not the name of an application."),
    )
}

#[must_use]
pub fn memo_ready(version: &str) -> Text {
    Text::new(format!("Memo {version} hazır"), format!("Memo {version} is ready"))
}

#[must_use]
pub fn installing(app: &str) -> Text {
    Text::new(format!("{app} kuruluyor"), format!("Installing {app}"))
}

#[must_use]
pub fn installed(app: &str) -> Text {
    Text::new(format!("{app} kuruldu"), format!("{app} is installed"))
}

#[must_use]
pub fn app_failed(app: &str) -> Text {
    Text::new(
        format!("{app} kurulamadı, ilk açılıştan sonra yeniden denenecek"),
        format!("{app} could not be installed, it will be tried again after the first start"),
    )
}

/// Added to the end when some applications are left for the first start.
#[must_use]
pub fn apps_missing(apps: &[&str]) -> Text {
    let names = apps.join(", ");
    Text::new(
        format!("İlk açılıştan sonra kurulacak uygulamalar: {names}."),
        format!("Applications that will be installed after the first start: {names}."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules of the brand for words.
    #[test]
    fn every_sentence_follows_the_rules() {
        let mut all = all();
        all.extend([
            disk_too_small(16_008_609_792, 30_000_000_000),
            space_too_small(1_500_000_000, 30_000_000_000),
            user_taken("root"),
            app_unknown("x"),
            installing("Firefox"),
            installed("Firefox"),
            app_failed("Firefox"),
            apps_missing(&["Firefox", "GIMP"]),
        ]);
        for text in all {
            for (language, sentence) in [("tr", &text.tr), ("en", &text.en)] {
                assert!(!sentence.is_empty(), "{text:?}");
                assert!(!sentence.contains(['!', '\'']), "{sentence}");
                assert!(!sentence.contains("  "), "{sentence}");
                assert_eq!(sentence.trim(), sentence, "{sentence}");
                let lower = sentence.to_lowercase();
                let internal =
                    ["bootc", "ostree", "flatpak", "luks", "skopeo", "grub", "btrfs", "systemd"];
                for word in internal {
                    assert!(!lower.contains(word), "{language}: {sentence}");
                }
                for word in ["lütfen", "please", "sorry", "üzgün", "maalesef"] {
                    assert!(!lower.contains(word), "{language}: {sentence}");
                }
            }
            assert_ne!(text.tr, text.en);
            // A full sentence in one language is a full sentence in the other.
            assert_eq!(text.tr.ends_with('.'), text.en.ends_with('.'), "{text:?}");
        }
    }

    #[test]
    fn sizes_are_written_in_the_language() {
        let text = space_too_small(1_500_000_000, 30_000_000_000);
        assert_eq!(text.tr, "Seçilen boş alan çok küçük: 1,5 GB. Hale en az 30 GB ister.");
        assert!(text.en.contains("1.5 GB"));
    }

    #[test]
    fn unknown_names_are_shortened_and_cleaned() {
        let text = app_unknown(&format!("a\n{}", "b".repeat(200)));
        assert!(text.en.len() < 110);
        assert!(!text.en.contains('\n'));
    }
}
