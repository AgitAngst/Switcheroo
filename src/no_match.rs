//! Единое решение маршрута ссылки: совпавшее правило старше всего, затем
//! удержанный Shift (`force_picker`) — окно выбора с предвыбором цели, и
//! только без совпавшего правила — настройка «если нет совпадений»
//! (`config::NoMatchAction`). Один алгоритм для входа по аргументу команды
//! (`main::route_once`), адреса, принятого уже открытому окну выбора по
//! IPC (`picker::PickerApp::apply_incoming_message`) и строки проверки
//! ссылки в настройках (`settings::SettingsApp::test_result`): вызывающие
//! подают кандидатов своего списка и проверку профиля, решение одно.
//!
//! Не угадывать: неоднозначность (ноль или несколько запущенных доступных
//! браузеров), недоступность запасного браузера/профиля и — у вызывающих,
//! после решения — ошибка запуска ведут в окно выбора, а не в прямой запуск
//! наугад. Правила эта настройка не меняет: «Не открывать» без Shift
//! гасит запуск до всякой запасной логики.

use crate::browsers::Browser;
use crate::config::{FallbackTarget, NoMatchAction};
use crate::rules::{ProfileRef, Rule, RuleAction, RuleResolution};
use std::collections::HashSet;

/// Кандидат решения из списка вызывающего: нормализованный exe, есть ли
/// файл на диске, виден ли браузер в окне выбора и запущен ли он (снимок
/// процессов вызывающего: свежий на каждый новый запрос — CLI-вход, IPC
/// в открытое окно и проверка ссылки в настройках берут его в момент
/// решения, а не на показ окна).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub norm: String,
    pub exists: bool,
    pub picker_visible: bool,
    pub running: bool,
}

/// Кандидаты ядра из полного списка вызывающего (явно заданная цель —
/// правило или запасной браузер — ищется в нём целиком, включая скрытые
/// из окна выбора): видимость — по набору нормализованных exe picker,
/// запущенность — по снимку имён процессов вызывающего на этот запрос.
pub fn candidates_from(
    full: &[Browser],
    picker_visible: &HashSet<String>,
    running_names: &HashSet<String>,
) -> Vec<Candidate> {
    full.iter()
        .map(|b| {
            let norm = crate::browsers::normalize_exe(&b.exe);
            Candidate {
                picker_visible: picker_visible.contains(&norm),
                running: crate::running::is_running(&b.exe, running_names),
                norm,
                exists: b.exists,
            }
        })
        .collect()
}

/// Чем прямой запуск обоснован: правилом, единственным запущенным или
/// выбранным запасным браузером (для журнала и текста проверки ссылки).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectCause {
    Rule,
    OnlyRunningBrowser,
    FallbackBrowser,
}

/// Цель предвыбора в окне выбора: браузер и его необязательный
/// профиль/контейнер (как у действия правила «Показать выбор»).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreselectTarget {
    pub target: String,
    pub profile: Option<ProfileRef>,
}

/// Почему решение ушло в окно выбора: живой маршрут от причины не зависит
/// (везде показ), строку проверки ссылки причины различают дословно.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerReason {
    /// Обычный показ без прямого кандидата (значение по умолчанию, Shift,
    /// «Показать выбор», нет недоступного запасного повода).
    Plain,
    /// Браузер правила не найден в списке или exe отсутствует на диске.
    RuleBrowserUnavailable,
    /// Профиль/контейнер правила не разрешился в обнаружении.
    RuleProfileUnavailable,
    /// Запасной браузер не выбран (режим задан, цели нет).
    FallbackNotSelected,
    /// Запасной браузер не найден или exe отсутствует на диске.
    FallbackUnavailable,
    /// Профиль/контейнер запасного браузера не разрешился.
    FallbackProfileUnavailable,
    /// Запущено несколько доступных браузеров — единственный не определён.
    MultipleRunningBrowsers,
    /// Ни один доступный браузер не запущен.
    NoRunningBrowser,
    /// Ничья равной наивысшей специфичности разных целей при включённой
    /// настройке `ask_on_rule_tie`: окно выбора показывает только
    /// соперничающие варианты; предвыбор — первый представитель ничьи
    /// (прежний порядок), окно приложения — его правило.
    RuleTie,
}

/// Итог маршрутизации одного входа.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteDecision {
    /// Совпало «Не открывать» без Shift: ничего не открывать.
    Suppress,
    /// Открыть сразу в этом браузере (профиль — как у правила/запасной
    /// цели; `None` — эффективный профиль по умолчанию браузера).
    /// `app_window` — намерение окна приложения: ставится ядром только от
    /// совпавшего правила с этим флагом и никогда от запасного режима
    /// (единственный запущенный/запасной браузер режима не наследуют);
    /// вызывающий пропускает запуск через гейт окна приложения.
    Direct {
        target: String,
        profile: Option<ProfileRef>,
        cause: DirectCause,
        app_window: bool,
    },
    /// Показать окно выбора; предвыбор — если цель видна в списке
    /// вызывающего (невидимую цель вызывающий откатывает как раньше).
    /// `app_window` — намерение окна приложения у точного предвыбора
    /// совпавшего правила (только поддерживаемая комбинация у вызывающего);
    /// у действий без правила и у «Не открывать» под Shift — всегда `false`.
    Picker {
        preselect: Option<PreselectTarget>,
        reason: PickerReason,
        app_window: bool,
    },
}

fn find_candidate<'a>(candidates: &'a [Candidate], norm: &str) -> Option<&'a Candidate> {
    candidates.iter().find(|c| c.norm == norm)
}

/// Единственный запущенный доступный браузер: виден в окне выбора, exe на
/// диске и процесс со снимка; скрытые и отсутствующие не голосуют.
fn only_running(candidates: &[Candidate]) -> Option<&Candidate> {
    let mut running = candidates
        .iter()
        .filter(|c| c.picker_visible && c.exists && c.running);
    let first = running.next()?;
    if running.next().is_some() {
        return None;
    }
    Some(first)
}

impl PreselectTarget {
    fn of(target: &str, profile: Option<ProfileRef>) -> Self {
        PreselectTarget {
            target: target.to_string(),
            profile,
        }
    }
}

/// Прямой кандидат настройки «если нет совпадений» без совпавшего правила
/// и без Shift: для `OnlyRunningBrowser` — уникальный запущенный, для
/// `FallbackBrowser` — сохранённая цель (даже недоступная: предвыбору в
/// окне она всё равно цель), для `Picker` — никого.
fn would_be_direct_target(
    mode: NoMatchAction,
    fallback: Option<&FallbackTarget>,
    candidates: &[Candidate],
) -> Option<PreselectTarget> {
    match mode {
        NoMatchAction::Picker => None,
        NoMatchAction::OnlyRunningBrowser => {
            only_running(candidates).map(|c| PreselectTarget::of(&c.norm, None))
        }
        NoMatchAction::FallbackBrowser => {
            fallback.map(|fb| PreselectTarget::of(&fb.browser, fb.profile.clone()))
        }
    }
}

/// Единое решение маршрута. `hit` — победитель резолвера правил для полного
/// адреса и источника входа (или `None`); `profile_resolves` — проверка
/// «профиль/контейнер цели разрешился в обнаружении вызывающего» (`None` —
/// всегда да, эффективный профиль у правила/цели есть всегда).
pub fn decide<F>(
    hit: Option<&Rule>,
    force_picker: bool,
    mode: NoMatchAction,
    fallback: Option<&FallbackTarget>,
    candidates: &[Candidate],
    profile_resolves: F,
) -> RouteDecision
where
    F: Fn(&str, Option<&ProfileRef>) -> bool,
{
    if let Some(rule) = hit {
        let preselect = PreselectTarget::of(&rule.target, rule.profile.clone());
        // Shift старше любого действия правила: окно с предвыбором его
        // цели, правило не меняется (в том числе «Не открывать»).
        if force_picker {
            return RouteDecision::Picker {
                preselect: Some(preselect),
                reason: PickerReason::Plain,
                // «Не открывать» окна приложения не несёт даже под Shift:
                // вынужденный показ запускает выбор обычным путём (#9).
                app_window: rule.app_window && rule.action != RuleAction::DoNothing,
            };
        }
        return match rule.action {
            RuleAction::DoNothing => RouteDecision::Suppress,
            RuleAction::ShowPicker => RouteDecision::Picker {
                preselect: Some(preselect),
                reason: PickerReason::Plain,
                app_window: rule.app_window,
            },
            RuleAction::Open => match find_candidate(candidates, &rule.target) {
                Some(c) if c.exists => {
                    if profile_resolves(&rule.target, rule.profile.as_ref()) {
                        RouteDecision::Direct {
                            target: rule.target.clone(),
                            profile: rule.profile.clone(),
                            cause: DirectCause::Rule,
                            app_window: rule.app_window,
                        }
                    } else {
                        RouteDecision::Picker {
                            preselect: Some(preselect),
                            reason: PickerReason::RuleProfileUnavailable,
                            app_window: false,
                        }
                    }
                }
                _ => RouteDecision::Picker {
                    preselect: Some(preselect),
                    reason: PickerReason::RuleBrowserUnavailable,
                    app_window: false,
                },
            },
        };
    }
    // Совпавшего правила нет: Shift отменяет и запасной прямой запуск —
    // окно выбора с предвыбором того, что запустилось бы без Shift.
    if force_picker {
        return RouteDecision::Picker {
            preselect: would_be_direct_target(mode, fallback, candidates),
            reason: PickerReason::Plain,
            // Без совпавшего правила намерения окна приложения нет никогда:
            // запасной запуск режима не наследует (#9, утечка исключена).
            app_window: false,
        };
    }
    match mode {
        NoMatchAction::Picker => RouteDecision::Picker {
            preselect: None,
            reason: PickerReason::Plain,
            app_window: false,
        },
        NoMatchAction::OnlyRunningBrowser => match only_running(candidates) {
            Some(c) => RouteDecision::Direct {
                target: c.norm.clone(),
                profile: None,
                cause: DirectCause::OnlyRunningBrowser,
                app_window: false,
            },
            None => {
                let any_running = candidates
                    .iter()
                    .any(|c| c.picker_visible && c.exists && c.running);
                RouteDecision::Picker {
                    preselect: None,
                    reason: if any_running {
                        PickerReason::MultipleRunningBrowsers
                    } else {
                        PickerReason::NoRunningBrowser
                    },
                    app_window: false,
                }
            }
        },
        NoMatchAction::FallbackBrowser => {
            let Some(fb) = fallback else {
                return RouteDecision::Picker {
                    preselect: None,
                    reason: PickerReason::FallbackNotSelected,
                    app_window: false,
                };
            };
            let preselect = PreselectTarget::of(&fb.browser, fb.profile.clone());
            match find_candidate(candidates, &fb.browser) {
                Some(c) if c.exists => {
                    if profile_resolves(&fb.browser, fb.profile.as_ref()) {
                        RouteDecision::Direct {
                            target: fb.browser.clone(),
                            profile: fb.profile.clone(),
                            cause: DirectCause::FallbackBrowser,
                            app_window: false,
                        }
                    } else {
                        RouteDecision::Picker {
                            preselect: Some(preselect),
                            reason: PickerReason::FallbackProfileUnavailable,
                            app_window: false,
                        }
                    }
                }
                _ => RouteDecision::Picker {
                    preselect: Some(preselect),
                    reason: PickerReason::FallbackUnavailable,
                    app_window: false,
                },
            }
        }
    }
}

/// Единое решение по итогу резолвера с ничьей (`rules::RuleResolution`):
/// спрашивающая ничья (`ask_on_tie` и несколько целей при равном ранге) —
/// всегда окно выбора с причиной `RuleTie` и предвыбором первого
/// представителя прежнего порядка: ни прямой запуск, ни подавление, ни
/// запасная настройка «если нет совпадений» (совпавшее правило старше),
/// ни Shift и не буферный `force_picker` не меняют исхода, а окно внутри
/// отфильтрует соперничающие варианты. Окно приложения предвыбора — от
/// правила первого представителя (и не от его «Не открывать»); прочие
/// варианты ничьи picker несёт сам (`TieTarget::app_window`). Без
/// спрашивающей ничьи — `decide` победителя прежнего порядка: выключенная
/// настройка, единственный победитель и отсутствие совпадений идут
/// прежними путями ядра (правило, Shift, запасной/единственный режимы).
pub fn decide_resolution<F>(
    resolution: &RuleResolution<'_>,
    ask_on_tie: bool,
    force_picker: bool,
    mode: NoMatchAction,
    fallback: Option<&FallbackTarget>,
    candidates: &[Candidate],
    profile_resolves: F,
) -> RouteDecision
where
    F: Fn(&str, Option<&ProfileRef>) -> bool,
{
    if ask_on_tie && resolution.is_tie() {
        // `is_tie` гарантирует представителей; первый — прежний победитель.
        let first = resolution
            .tied_rules()
            .first()
            .expect("tie has representatives");
        return RouteDecision::Picker {
            preselect: Some(PreselectTarget::of(
                &first.rule.target,
                first.rule.profile.clone(),
            )),
            reason: PickerReason::RuleTie,
            app_window: first.rule.app_window && first.rule.action != RuleAction::DoNothing,
        };
    }
    decide(
        resolution.winner_rule(),
        force_picker,
        mode,
        fallback,
        candidates,
        profile_resolves,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(norm: &str, exists: bool, visible: bool, running: bool) -> Candidate {
        Candidate {
            norm: norm.to_string(),
            exists,
            picker_visible: visible,
            running,
        }
    }

    fn rule(target: &str, action: RuleAction) -> Rule {
        Rule {
            pattern: "example.com".to_string(),
            target: target.to_string(),
            enabled: true,
            profile: None,
            action,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        }
    }

    fn profile_ref(id: &str) -> ProfileRef {
        ProfileRef {
            profile: id.to_string(),
            container: None,
        }
    }

    fn always(_: &str, _: Option<&ProfileRef>) -> bool {
        true
    }

    #[test]
    fn candidates_from_full_list_marks_visibility_and_fresh_running() {
        // Полный набор: скрытая явная цель присутствует кандидатом
        // (exists решает прямой запуск), видимость — только picker-список,
        // запущенность — переданный снимок по имени файла без регистра.
        let full = vec![
            Browser {
                name: "Visible".to_string(),
                exe: r"C:\X\visible.exe".to_string(),
                arg_template: vec!["%1".to_string()],
                is_default: false,
                exists: true,
            },
            Browser {
                name: "Hidden".to_string(),
                exe: r"C:\X\hidden.exe".to_string(),
                arg_template: vec!["%1".to_string()],
                is_default: false,
                exists: true,
            },
        ];
        let visible: HashSet<String> = [crate::browsers::normalize_exe(&full[0].exe)]
            .into_iter()
            .collect();
        let running: HashSet<String> = ["HIDDEN.EXE".to_string()].into_iter().collect();
        let candidates = candidates_from(&full, &visible, &running);
        assert_eq!(candidates.len(), 2);
        assert!(candidates[0].picker_visible && !candidates[0].running);
        assert!(!candidates[1].picker_visible && candidates[1].running);
        // Явная скрытая цель по полному набору адресуется напрямую ядром.
        let fb = FallbackTarget {
            browser: candidates[1].norm.clone(),
            profile: None,
        };
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Direct {
                target: candidates[1].norm.clone(),
                profile: None,
                cause: DirectCause::FallbackBrowser,
                app_window: false,
            }
        );
        // А единственный запущенный скрытого не считает: видимых запущенных нет.
        assert!(matches!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &candidates,
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::NoRunningBrowser,
                ..
            }
        ));
    }

    #[test]
    fn picker_mode_without_hit_is_plain_picker() {
        let decision = decide(
            None,
            false,
            NoMatchAction::Picker,
            None,
            &[candidate("a", true, true, true)],
            always,
        );
        assert_eq!(
            decision,
            RouteDecision::Picker {
                preselect: None,
                reason: PickerReason::Plain,
                app_window: false,
            }
        );
    }

    #[test]
    fn only_running_launches_the_unique_running_available_browser() {
        let candidates = [
            candidate("a", true, true, false),
            candidate("b", true, true, true),
            candidate("c", true, true, false),
        ];
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &candidates,
                always
            ),
            RouteDecision::Direct {
                target: "b".to_string(),
                profile: None,
                cause: DirectCause::OnlyRunningBrowser,
                app_window: false,
            }
        );
    }

    #[test]
    fn only_running_never_guesses_on_ambiguity_or_absence() {
        // Два запущенных доступных — неоднозначно.
        let two = [
            candidate("a", true, true, true),
            candidate("b", true, true, true),
        ];
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &two,
                always
            ),
            RouteDecision::Picker {
                preselect: None,
                reason: PickerReason::MultipleRunningBrowsers,
                app_window: false,
            }
        );
        // Ни одного запущенного — тоже окно.
        let none_running = [candidate("a", true, true, false)];
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &none_running,
                always
            ),
            RouteDecision::Picker {
                preselect: None,
                reason: PickerReason::NoRunningBrowser,
                app_window: false,
            }
        );
        // Запущенный, но exe отсутствует — недоступен, не кандидат.
        let missing = [candidate("a", false, true, true)];
        assert!(matches!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &missing,
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::NoRunningBrowser,
                ..
            }
        ));
        // Запущенный скрытый браузер не считается: видимого запущенного
        // нет — окно, а не запуск скрытого мимо выбора пользователя.
        let hidden = [
            candidate("a", true, false, true),
            candidate("b", true, true, false),
        ];
        assert!(matches!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &hidden,
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::NoRunningBrowser,
                ..
            }
        ));
        // Скрытый запущенный рядом с единственным видимым — неоднозначности
        // в окне выбора нет: виден ровно один.
        let mixed = [
            candidate("a", true, false, true),
            candidate("b", true, true, true),
        ];
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &mixed,
                always
            ),
            RouteDecision::Direct {
                target: "b".to_string(),
                profile: None,
                cause: DirectCause::OnlyRunningBrowser,
                app_window: false,
            }
        );
    }

    #[test]
    fn fallback_browser_launches_selected_target_with_profile() {
        let fb = FallbackTarget {
            browser: "b".to_string(),
            profile: Some(profile_ref("Profile 2")),
        };
        let candidates = [
            candidate("a", true, true, false),
            candidate("b", true, true, false),
        ];
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Direct {
                target: "b".to_string(),
                profile: Some(profile_ref("Profile 2")),
                cause: DirectCause::FallbackBrowser,
                app_window: false,
            }
        );
    }

    #[test]
    fn fallback_unavailable_or_unselected_goes_to_picker_without_guessing() {
        let no_target: Option<FallbackTarget> = None;
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                no_target.as_ref(),
                &[candidate("a", true, true, true)],
                always
            ),
            RouteDecision::Picker {
                preselect: None,
                reason: PickerReason::FallbackNotSelected,
                app_window: false,
            }
        );
        // Цель не найдена в списке — окно с её предвыбором-целью (вызывающий
        // невидимую откатит), прямого запуска нет.
        let fb = FallbackTarget {
            browser: "gone".to_string(),
            profile: None,
        };
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &[candidate("a", true, true, true)],
                always
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("gone", None)),
                reason: PickerReason::FallbackUnavailable,
                app_window: false,
            }
        );
        // Цель есть, но exe отсутствует — окно, не запуск.
        let missing = FallbackTarget {
            browser: "a".to_string(),
            profile: None,
        };
        assert!(matches!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                Some(&missing),
                &[candidate("a", false, true, false)],
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::FallbackUnavailable,
                ..
            }
        ));
        // Профиль запасного не разрешился — окно с предвыбором цели.
        let with_profile = FallbackTarget {
            browser: "a".to_string(),
            profile: Some(profile_ref("Profile 9")),
        };
        assert_eq!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                Some(&with_profile),
                &[candidate("a", true, true, false)],
                |_, _| false
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("a", Some(profile_ref("Profile 9")))),
                reason: PickerReason::FallbackProfileUnavailable,
                app_window: false,
            }
        );
    }

    #[test]
    fn matched_rule_always_beats_no_match_setting() {
        let fb = FallbackTarget {
            browser: "fb".to_string(),
            profile: None,
        };
        let candidates = [
            candidate("fb", true, true, true),
            candidate("rule", true, true, false),
        ];
        // «Открыть сразу» правила — прямой запуск именно цели правила.
        assert_eq!(
            decide(
                Some(&rule("rule", RuleAction::Open)),
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Direct {
                target: "rule".to_string(),
                profile: None,
                cause: DirectCause::Rule,
                app_window: false,
            }
        );
        // «Не открывать» уважается настройкой «если нет совпадений»: совпадение есть.
        assert_eq!(
            decide(
                Some(&rule("rule", RuleAction::DoNothing)),
                false,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &candidates,
                always
            ),
            RouteDecision::Suppress
        );
        // «Показать выбор» — окно с предвыбором цели правила.
        assert_eq!(
            decide(
                Some(&rule("rule", RuleAction::ShowPicker)),
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("rule", None)),
                reason: PickerReason::Plain,
                app_window: false,
            }
        );
    }

    #[test]
    fn rule_direct_unavailable_or_missing_profile_goes_to_picker() {
        let target_missing = [candidate("a", true, true, false)];
        assert!(matches!(
            decide(
                Some(&rule("gone", RuleAction::Open)),
                false,
                NoMatchAction::Picker,
                None,
                &target_missing,
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::RuleBrowserUnavailable,
                ..
            }
        ));
        let exe_missing = [candidate("rule", false, true, false)];
        assert!(matches!(
            decide(
                Some(&rule("rule", RuleAction::Open)),
                false,
                NoMatchAction::Picker,
                None,
                &exe_missing,
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::RuleBrowserUnavailable,
                ..
            }
        ));
        let mut with_profile = rule("rule", RuleAction::Open);
        with_profile.profile = Some(profile_ref("Profile 9"));
        assert_eq!(
            decide(
                Some(&with_profile),
                false,
                NoMatchAction::Picker,
                None,
                &[candidate("rule", true, true, false)],
                |_, _| false
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("rule", Some(profile_ref("Profile 9")))),
                reason: PickerReason::RuleProfileUnavailable,
                app_window: false,
            }
        );
    }

    #[test]
    fn app_window_only_from_matched_rule_never_from_fallback_modes() {
        // Пересечение #9×#10: намерение окна приложения ставит только
        // совпавшее правило; запасные режимы и Shift без правила — никогда.
        let mut app_rule = rule("rule", RuleAction::Open);
        app_rule.app_window = true;
        let candidates = [
            candidate("rule", true, true, true),
            candidate("fb", true, true, true),
        ];
        let fb = FallbackTarget {
            browser: "fb".to_string(),
            profile: None,
        };
        // Прямой запуск app-правила несёт намерение.
        assert!(matches!(
            decide(
                Some(&app_rule),
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Direct {
                app_window: true,
                cause: DirectCause::Rule,
                ..
            }
        ));
        // «Показать выбор» app-правила — picker с намерением у предвыбора.
        let mut show_app = rule("rule", RuleAction::ShowPicker);
        show_app.app_window = true;
        assert!(matches!(
            decide(
                Some(&show_app),
                false,
                NoMatchAction::Picker,
                None,
                &candidates,
                always
            ),
            RouteDecision::Picker {
                app_window: true,
                ..
            }
        ));
        // Shift поверх app-правила «Открыть сразу» — picker с намерением.
        assert!(matches!(
            decide(
                Some(&app_rule),
                true,
                NoMatchAction::Picker,
                None,
                &candidates,
                always
            ),
            RouteDecision::Picker {
                app_window: true,
                ..
            }
        ));
        // Shift поверх «Не открывать» (app-флаг импортом) — picker без намерения.
        let mut nothing_app = rule("rule", RuleAction::DoNothing);
        nothing_app.app_window = true;
        assert_eq!(
            decide(
                Some(&nothing_app),
                true,
                NoMatchAction::Picker,
                None,
                &candidates,
                always
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("rule", None)),
                reason: PickerReason::Plain,
                app_window: false,
            }
        );
        // Без правила: запасной/browser и единственный запущенный — без app.
        assert!(matches!(
            decide(
                None,
                false,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Direct {
                app_window: false,
                cause: DirectCause::FallbackBrowser,
                ..
            }
        ));
        assert!(matches!(
            decide(
                None,
                true,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Picker {
                app_window: false,
                ..
            }
        ));
        // Недоступная цель app-правила — picker без намерения (как раньше у #9).
        let missing = [candidate("other", true, true, false)];
        assert!(matches!(
            decide(
                Some(&app_rule),
                false,
                NoMatchAction::Picker,
                None,
                &missing,
                always
            ),
            RouteDecision::Picker {
                reason: PickerReason::RuleBrowserUnavailable,
                app_window: false,
                ..
            }
        ));
    }

    #[test]
    fn shift_always_shows_picker_above_rules_and_no_match() {
        let fb = FallbackTarget {
            browser: "fb".to_string(),
            profile: Some(profile_ref("Profile 1")),
        };
        let candidates = [
            candidate("fb", true, true, false),
            candidate("run", true, true, true),
            candidate("rule", true, true, false),
        ];
        // Shift поверх «Открыть сразу» и «Не открывать» — окно с предвыбором
        // цели совпавшего правила (прежнее поведение #5).
        for action in [RuleAction::Open, RuleAction::DoNothing] {
            assert_eq!(
                decide(
                    Some(&rule("rule", action)),
                    true,
                    NoMatchAction::FallbackBrowser,
                    Some(&fb),
                    &candidates,
                    always
                ),
                RouteDecision::Picker {
                    preselect: Some(PreselectTarget::of("rule", None)),
                    reason: PickerReason::Plain,
                    app_window: false,
                },
                "Shift поверх {action:?}"
            );
        }
        // Shift без совпавшего правила отменяет запасной прямой запуск:
        // окно с предвыбором запасной цели (профиль — её же).
        assert_eq!(
            decide(
                None,
                true,
                NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                always
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("fb", Some(profile_ref("Profile 1")))),
                reason: PickerReason::Plain,
                app_window: false,
            }
        );
        // Shift поверх единственного запущенного — окно с его предвыбором.
        assert_eq!(
            decide(
                None,
                true,
                NoMatchAction::OnlyRunningBrowser,
                None,
                &candidates,
                always
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget::of("run", None)),
                reason: PickerReason::Plain,
                app_window: false,
            }
        );
        // Shift в обычном режиме — просто окно, предвыбора нет.
        assert_eq!(
            decide(None, true, NoMatchAction::Picker, None, &candidates, always),
            RouteDecision::Picker {
                preselect: None,
                reason: PickerReason::Plain,
                app_window: false,
            }
        );
    }

    #[test]
    fn tie_resolution_asking_picker_beats_fallback_and_force() {
        // Ничья × запасной режим × Shift/буфер (force_picker): спрашивающая
        // ничья — окно с предвыбором первого и его app-намерением, запасной
        // браузер ни при каком force не запускается и не предвыбирается.
        let mut first = rule("a", RuleAction::Open);
        first.app_window = true;
        let rules = vec![first, rule("b", RuleAction::Open)];
        let resolution =
            crate::rules::resolution_for_url_source("https://example.com/", &rules, None);
        assert!(resolution.is_tie());
        let fb = FallbackTarget {
            browser: "fb".to_string(),
            profile: None,
        };
        for force in [false, true] {
            assert_eq!(
                decide_resolution(
                    &resolution,
                    true,
                    force,
                    NoMatchAction::FallbackBrowser,
                    Some(&fb),
                    &[candidate("fb", true, true, false)],
                    always,
                ),
                RouteDecision::Picker {
                    preselect: Some(PreselectTarget {
                        target: "a".to_string(),
                        profile: None,
                    }),
                    reason: PickerReason::RuleTie,
                    app_window: true,
                },
                "force_picker={force}"
            );
        }
    }

    #[test]
    fn tie_resolution_not_asking_keeps_old_order() {
        // Выключенный `ask_on_rule_tie`: ничья — прежний победитель по
        // порядку (прямой запуск первого «Открыть сразу»; «Не открывать»
        // первым — подавление), спрашивающий режим «Не открывать» не
        // подавляет и чужую цель не запускает.
        let rules = vec![rule("a", RuleAction::Open), rule("b", RuleAction::Open)];
        let resolution =
            crate::rules::resolution_for_url_source("https://example.com/", &rules, None);
        assert_eq!(
            decide_resolution(
                &resolution,
                false,
                false,
                NoMatchAction::Picker,
                None,
                &[candidate("a", true, true, false)],
                always,
            ),
            RouteDecision::Direct {
                target: "a".to_string(),
                profile: None,
                cause: DirectCause::Rule,
                app_window: false,
            }
        );
        let mut nothing = rule("a", RuleAction::DoNothing);
        nothing.app_window = true;
        let rules = vec![nothing, rule("b", RuleAction::Open)];
        let resolution =
            crate::rules::resolution_for_url_source("https://example.com/", &rules, None);
        assert!(resolution.is_tie());
        assert_eq!(
            decide_resolution(
                &resolution,
                true,
                false,
                NoMatchAction::Picker,
                None,
                &[],
                always,
            ),
            RouteDecision::Picker {
                preselect: Some(PreselectTarget {
                    target: "a".to_string(),
                    profile: None,
                }),
                reason: PickerReason::RuleTie,
                app_window: false,
            },
            "app-намерение «Не открывать» не несёт и под спрашивающей ничьей"
        );
        assert_eq!(
            decide_resolution(
                &resolution,
                false,
                false,
                NoMatchAction::Picker,
                None,
                &[],
                always,
            ),
            RouteDecision::Suppress
        );
    }
}
