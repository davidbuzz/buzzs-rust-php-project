# App function audit: where real pages are slower than C

WordPress and MediaWiki pages from `perf/bench/timing.py` (25 pages, warm, opcache on, production settings), this engine (`0ac3f341`) against PHP 8.5.12.

## How it was measured

- **Time per function and the delay it adds**: a sampling profiler that runs the same in both engines (an `auto_prepend_file` with a `pcntl` `SIGWINCH` handler recording `debug_backtrace()`, signalled 1,000 times a second; 250 page requests). Low overhead: ours/C overall is 4.14x, as the pages unprofiled (4.1x). A sample is about 1 ms; **self** time is the function itself, not what it calls.
- **Calls, typical and worst time per call**: every call timed through each engine's observer hooks (C: an observer extension; ours: `php-ext-zendtest/src/fnprof.rs`, on with `FNPROF_OUT`; 125 page requests). Timing each call slows both engines unevenly, so only per-call times are taken from it, and they run high. Typical = median, as a power-of-two bucket's middle (96 ns, 192 ns, 384 ns, 768 ns, 1.5 µs ...); both include what the call calls.
- Functions with fewer than 5 samples in both engines are left out. A closure's times are from the trace (marked †), as the samples name closures by call site.

**Result**: of 1632 functions, **1552 are more than 1.10x slower than C** and 80 are not. Ours adds 229.8 ms of self time per page request (73.2 ms in C, 303.0 ms in ours).

## By area

| area | C self / request | ours self / request | ours ÷ C | added delay / request | share of delay |
|---|---:|---:|---:|---:|---:|
| User code (PHP functions, methods, closures) | 32.9 ms | 195.8 ms | 5.95 | 162.9 ms | 70.9% |
| Code loading (include/require/eval, file top level) | 1.6 ms | 25.8 ms | 16.26 | 24.2 ms | 10.5% |
| Built-ins: other | 13.8 ms | 28.9 ms | 2.09 | 15.1 ms | 6.6% |
| Built-ins: regex (preg_*) | 2.7 ms | 10.8 ms | 4.01 | 8.1 ms | 3.5% |
| Built-ins: database (mysqli) | 18.1 ms | 24.6 ms | 1.36 | 6.5 ms | 2.8% |

## Every function more than 1.10x slower than C, by added delay

| # | function | kind | calls / request | C typical | ours typical | C worst | ours worst | ours ÷ C | added delay / request | cumulative share |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `require_once` | loading | — | — | — | — | — | 28.74 | 14.31 ms | 6.2% |
| 2 | `apply_filters` | user | 6,390.4 | 96 ns | 768 ns | 8.4 ms | 4.8 ms | 4.23 | 5.53 ms | 8.6% |
| 3 | `WP_Theme_JSON::sanitize` | user | 13.7 | 196.6 µs | 786.4 µs | 2.3 ms | 9.6 ms | 5.01 | 5.43 ms | 11.0% |
| 4 | `eval` | loading | — | — | — | — | — | 7.42 | 5.01 ms | 13.2% |
| 5 | `mysqli::query` | built-in | 27.4 | 196.6 µs | 196.6 µs | 10.1 ms | 3.0 ms | 1.36 | 4.56 ms | 15.2% |
| 6 | `WP_Hook::apply_filters` | user | 426.5 | 1.5 µs | 12.3 µs | 30.8 ms | 238.6 ms | 6.83 | 3.82 ms | 16.8% |
| 7 | `Wikimedia\Rdbms\DatabaseDomain::newFromId` | user | 121.2 | 3.1 µs | 12.3 µs | 57.8 µs | 184.0 µs | 26.61 | 3.18 ms | 18.2% |
| 8 | `preg_replace` | built-in | 900.1 | 384 ns | 1.5 µs | 130.1 µs | 155.9 µs | 4.42 | 3.14 ms | 19.6% |
| 9 | `preg_match` | built-in | 950.3 | 192 ns | 768 ns | 46.8 µs | 66.6 µs | 3.32 | 2.79 ms | 20.8% |
| 10 | `require` | loading | — | — | — | — | — | 13.14 | 2.72 ms | 22.0% |
| 11 | `unserialize` | built-in | 54.4 | 1.5 µs | 3.1 µs | 1.0 ms | 6.9 ms | 5.85 | 2.39 ms | 23.0% |
| 12 | `include` | loading | — | — | — | — | — | 34.38 | 2.14 ms | 23.9% |
| 13 | `get_option` | user | 425.0 | 3.1 µs | 24.6 µs | 859.5 µs | 1.3 ms | 15.26 | 1.94 ms | 24.8% |
| 14 | `WP_Theme_JSON::__construct` | user | 13.7 | 196.6 µs | 786.4 µs | 3.8 ms | 22.2 ms | 21.10 | 1.69 ms | 25.5% |
| 15 | `WP_Scripts::get_highest_fetchpriority_with_dependents` | user | 1,203.0 | 384 ns | 3.1 µs | 2.4 ms | 13.4 ms | 11.07 | 1.65 ms | 26.2% |
| 16 | `_wp_to_kebab_case` | user | 279.5 | 768 ns | 12.3 µs | 36.5 µs | 176.8 µs | 102.75 | 1.63 ms | 26.9% |
| 17 | `WP_REST_Server::get_routes` | user | 2.5 | 196.6 µs | 1.6 ms | 756.2 µs | 3.2 ms | 11.88 | 1.48 ms | 27.6% |
| 18 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::dataState` | user | — | 98.3 µs | — | 51.4 ms | — | 15.52 | 1.45 ms | 28.2% |
| 19 | `WP_HTML_Tag_Processor::parse_next_attribute` | user | 238.2 | 768 ns | 6.1 µs | 49.5 µs | 210.8 µs | 15.67 | 1.41 ms | 28.8% |
| 20 | `array_all` | built-in | 1,210.8 | 192 ns | 1.5 µs | 40.9 µs | 93.9 µs | 27.38 | 1.37 ms | 29.4% |
| 21 | `file_get_contents` | built-in | 68.1 | 12.3 µs | 24.6 µs | 514.8 µs | 461.6 µs | 2.65 | 1.37 ms | 30.0% |
| 22 | `register_block_type_from_metadata` | user | 41.4 | 24.6 µs | 196.6 µs | 598.4 µs | 2.6 ms | 10.03 | 1.30 ms | 30.6% |
| 23 | `str_replace` | built-in | 2,125.4 | 96 ns | 384 ns | 104.1 µs | 68.7 µs | 3.57 | 1.28 ms | 31.1% |
| 24 | `mysqli_query` | built-in | 12.2 | 196.6 µs | 196.6 µs | 9.2 ms | 25.2 ms | 1.28 | 1.28 ms | 31.7% |
| 25 | `WP_Object_Cache::get` | user | 615.4 | 384 ns | 3.1 µs | 159.1 µs | 173.3 µs | 7.49 | 1.27 ms | 32.3% |
| 26 | `AutoLoader::find` | user | 115.2 | 192 ns | 768 ns | 88.8 µs | 225.8 µs | 12.52 | 1.24 ms | 32.8% |
| 27 | `Wikimedia\Rdbms\Database::attemptQuery` | user | 27.4 | 196.6 µs | 196.6 µs | 10.1 ms | 3.3 ms | 10.60 | 1.15 ms | 33.3% |
| 28 | `Wikimedia\Rdbms\LoadBalancer::reuseOrOpenConnectionForNewRef` | user | 30.0 | 24.6 µs | 98.3 µs | 2.2 ms | 10.8 ms | 9.47 | 1.15 ms | 33.8% |
| 29 | `wp_cache_get` | user | 586.3 | 768 ns | 6.1 µs | 159.3 µs | 175.2 µs | 37.00 | 1.15 ms | 34.3% |
| 30 | `Wikimedia\Rdbms\DatabaseMySQL::doSingleStatementQuery` | user | 27.4 | 196.6 µs | 196.6 µs | 10.1 ms | 3.1 ms | 92.33 | 1.10 ms | 34.8% |
| 31 | `WP_Theme_JSON::remove_keys_not_in_schema` | user | 1,239.3 | 768 ns | 3.1 µs | 1.4 ms | 6.3 ms | 2.85 | 1.05 ms | 35.2% |
| 32 | `wp_is_numeric_array` | user | 1,154.0 | 384 ns | 1.5 µs | 41.1 µs | 219.1 µs | 85.33 | 1.01 ms | 35.7% |
| 33 | `Wikimedia\Rdbms\DBConnRef::__construct` | user | 30.4 | 6.1 µs | 24.6 µs | 58.8 µs | 267.4 µs | 12.41 | 1.00 ms | 36.1% |
| 34 | `preg_match_all` | built-in | 297.8 | 192 ns | 1.5 µs | 35.0 µs | 141.6 µs | 8.03 | 0.98 ms | 36.5% |
| 35 | `WP_Hook::add_filter` | user | 379.0 | 384 ns | 3.1 µs | 37.1 µs | 473.1 µs | 5.08 | 0.98 ms | 37.0% |
| 36 | `wp_parse_args` | user | 732.8 | 192 ns | 1.5 µs | 146.0 µs | 147.6 µs | 19.00 | 0.94 ms | 37.4% |
| 37 | `LocalisationCache::loadSubitem` | user | 24.7 | 393.2 µs | 786.4 µs | 5.2 ms | 16.4 ms | 17.43 | 0.92 ms | 37.8% |
| 38 | `_wp_array_get` | user | 834.8 | 96 ns | 384 ns | 46.3 µs | 57.3 µs | 3.15 | 0.92 ms | 38.2% |
| 39 | `preg_replace_callback` | built-in | 154.3 | 384 ns | 768 ns | 8.5 ms | 880.7 µs | 4.21 | 0.90 ms | 38.6% |
| 40 | `MessageCache::normalizeKey` | user | 31.1 | 1.5 µs | 6.1 µs | 33.8 µs | 77.2 µs | 222.00 | 0.88 ms | 39.0% |
| 41 | `translate_with_gettext_context` | user | 523.5 | 768 ns | 3.1 µs | 949.5 µs | 799.2 µs | 37.83 | 0.88 ms | 39.3% |
| 42 | `get_translations_for_domain` | user | 1,109.4 | 48 ns | 384 ns | 203.6 µs | 702.7 µs | 11.80 | 0.86 ms | 39.7% |
| 43 | `WP_Theme_JSON::resolve_custom_css_format` | user | 1,457.7 | 384 ns | 3.1 µs | 688.9 µs | 2.4 ms | 3.91 | 0.78 ms | 40.1% |
| 44 | `{closure} ServiceContainer.php:440` | user | — | — | — | — | — | 28.71 | 0.78 ms | 40.4% |
| 45 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::startDocument` | user | — | 24.6 µs | — | 729.9 µs | — | 5.60 | 0.77 ms | 40.7% |
| 46 | `Wikimedia\RemexHtml\TreeBuilder\InsertionMode::__construct` | user | — | 192 ns | — | 33.8 µs | — | 12.94 | 0.76 ms | 41.1% |
| 47 | `Wikimedia\Rdbms\Platform\SQLPlatform::selectSQLText` | user | 26.6 | 49.2 µs | 98.3 µs | 870.0 µs | 3.3 ms | 7.93 | 0.75 ms | 41.4% |
| 48 | `MediaWiki\Parser\PPFrame_Hash::expand` | user | — | 12.3 µs | — | 8.0 ms | — | 13.40 | 0.74 ms | 41.7% |
| 49 | `Wikimedia\Rdbms\Database::executeQuery` | user | 27.4 | 196.6 µs | 393.2 µs | 10.2 ms | 3.6 ms | 13.86 | 0.72 ms | 42.0% |
| 50 | `MediaWiki\Parser\Preprocessor_Hash::buildDomTreeArrayFromText` | user | — | 12.3 µs | — | 319.9 µs | — | 7.84 | 0.68 ms | 42.3% |
| 51 | `array_unshift` | built-in | 420.5 | 96 ns | 768 ns | 53.1 µs | 42.0 µs | 8.12 | 0.68 ms | 42.6% |
| 52 | `WP_Theme_JSON::get_block_nodes` | user | 2.6 | 24.6 µs | 196.6 µs | 231.0 µs | 658.8 µs | 8.22 | 0.66 ms | 42.9% |
| 53 | `MessageCache::getMessageForLang` | user | 31.1 | 24.6 µs | 786.4 µs | 19.9 ms | 49.7 ms | 6.50 | 0.66 ms | 43.2% |
| 54 | `Wikimedia\Rdbms\DBConnRef::__call` | user | 59.7 | 49.2 µs | 98.3 µs | 10.3 ms | 11.2 ms | 55.33 | 0.65 ms | 43.5% |
| 55 | `MediaWiki\Language\Language::ucfirst` | user | 32.0 | 768 ns | 3.1 µs | 40.8 µs | 60.8 µs | 14.42 | 0.64 ms | 43.8% |
| 56 | `WP_Block::render` | user | — | 196.6 µs | — | 25.0 ms | — | 24.00 | 0.64 ms | 44.0% |
| 57 | `Wikimedia\RemexHtml\TreeBuilder\CachingStack::push` | user | — | 1.5 µs | — | 26.2 µs | — | 8.67 | 0.64 ms | 44.3% |
| 58 | `WP_Theme_JSON::get_blocks_metadata` | user | 13.9 | 6.1 µs | 24.6 µs | 3.5 ms | 21.3 ms | 4.79 | 0.64 ms | 44.6% |
| 59 | `Wikimedia\ObjectCache\WANObjectCache::fetchOrRegenerate` | user | 0.6 | 786.4 µs | 1.6 ms | 4.5 ms | 10.2 ms | 10.94 | 0.64 ms | 44.9% |
| 60 | `translate_settings_using_i18n_schema` | user | 389.4 | 768 ns | 6.1 µs | 220.2 µs | 1.0 ms | 5.82 | 0.64 ms | 45.1% |
| 61 | `wp_normalize_path` | user | 240.0 | 1.5 µs | 6.1 µs | 40.9 µs | 66.6 µs | 8.52 | 0.63 ms | 45.4% |
| 62 | `call_user_func` | built-in | 2.0 | 768 ns | 6.1 µs | 9.5 ms | 10.7 ms | 14.00 | 0.62 ms | 45.7% |
| 63 | `WP_Theme_JSON::merge` | user | 2.4 | 98.3 µs | 393.2 µs | 419.6 µs | 1.6 ms | 7.16 | 0.62 ms | 46.0% |
| 64 | `array_pop` | built-in | 555.0 | 48 ns | 384 ns | 57.1 µs | 26.6 µs | 4.42 | 0.62 ms | 46.2% |
| 65 | `strcspn` | built-in | 1,733.0 | 48 ns | 192 ns | 39.9 µs | 69.1 µs | 5.29 | 0.60 ms | 46.5% |
| 66 | `Wikimedia\Rdbms\DBConnRef::ensureConnection` | user | 60.4 | 3.1 µs | 24.6 µs | 2.3 ms | 11.1 ms | 11.50 | 0.59 ms | 46.7% |
| 67 | `Wikimedia\Services\ServiceContainer::getService` | user | 164.9 | 192 ns | 384 ns | 2.0 ms | 8.4 ms | 4.77 | 0.59 ms | 47.0% |
| 68 | `_wp_array_set` | user | 105.3 | 384 ns | 1.5 µs | 29.6 µs | 63.0 µs | 10.19 | 0.59 ms | 47.3% |
| 69 | `wp_load_alloptions` | user | 426.8 | 1.5 µs | 12.3 µs | 945.4 µs | 1.9 ms | 7.04 | 0.58 ms | 47.5% |
| 70 | `Wikimedia\Minify\JavaScriptMinifier::minifyInternal` | user | 0.0 | 393.2 µs | 50.3 ms | 28.6 ms | 77.9 ms | 2.77 | 0.57 ms | 47.8% |
| 71 | `translate` | user | 580.0 | 768 ns | 3.1 µs | 169.4 µs | 540.3 µs | 47.33 | 0.56 ms | 48.0% |
| 72 | `MessageCache::get` | user | 31.1 | 98.3 µs | 786.4 µs | 19.9 ms | 49.7 ms | 3.72 | 0.54 ms | 48.2% |
| 73 | `WP_Scripts::get_dependents` | user | 141.7 | 96 ns | 384 ns | 145.4 µs | 1.0 ms | 3.27 | 0.54 ms | 48.5% |
| 74 | `Wikimedia\Rdbms\LoadBalancer::getConnection` | user | 29.6 | 12.3 µs | 49.2 µs | 60.3 µs | 934.7 µs | 6.95 | 0.52 ms | 48.7% |
| 75 | `next` | built-in | 456.4 | 96 ns | 384 ns | 39.0 µs | 37.2 µs | 6.95 | 0.52 ms | 48.9% |
| 76 | `MediaWiki\Message\Message::fetchMessage` | user | 61.4 | 12.3 µs | 49.2 µs | 20.0 ms | 49.8 ms | 10.14 | 0.51 ms | 49.1% |
| 77 | `Wikimedia\RemexHtml\TreeBuilder\CachingStack::pop` | user | — | 3.1 µs | — | 117.2 µs | — | 5.74 | 0.51 ms | 49.4% |
| 78 | `wp_get_block_css_selector` | user | 175.7 | 768 ns | 3.1 µs | 104.9 µs | 72.3 µs | 10.85 | 0.51 ms | 49.6% |
| 79 | `MediaWiki\MediaWikiServices::getService` | user | 164.9 | 384 ns | 1.5 µs | 2.0 ms | 8.4 ms | 9.40 | 0.50 ms | 49.8% |
| 80 | `{closure} ?:0` | user | — | — | — | — | — | 2.14 | 0.50 ms | 50.0% |
| 81 | `wp_installing` | user | 864.6 | 48 ns | 384 ns | 34.6 µs | 198.0 µs | 10.54 | 0.50 ms | 50.2% |
| 82 | `WP_HTML_Tag_Processor::parse_next_tag` | user | 66.5 | 768 ns | 6.1 µs | 37.0 µs | 141.9 µs | 18.14 | 0.48 ms | 50.5% |
| 83 | `Wikimedia\AtEase\AtEase::suppressWarnings` | user | 60.2 | 1.5 µs | 3.1 µs | 35.2 µs | 78.6 µs | 4.75 | 0.48 ms | 50.7% |
| 84 | `WP_Object_Cache::_exists` | user | 632.1 | 96 ns | 768 ns | 158.3 µs | 51.6 µs | 5.52 | 0.45 ms | 50.9% |
| 85 | `json_encode` | built-in | 46.0 | 768 ns | 3.1 µs | 1.5 ms | 3.6 ms | 2.70 | 0.45 ms | 51.1% |
| 86 | `MediaWiki\Html\Html::expandAttributes` | user | — | 3.1 µs | — | 2.7 ms | — | 7.06 | 0.44 ms | 51.2% |
| 87 | `{closure:Composer\Autoload\ClassLoader::initializeIncludeClosure():575}` † | user | 4.9 | 1.5 µs | 24.6 µs | 107.2 µs | 7.1 ms | 9.09 | 0.43 ms | 51.4% |
| 88 | `WP_HTML_Tag_Processor::base_class_next_token` | user | 77.5 | 6.1 µs | 49.2 µs | 1.7 ms | 7.4 ms | 3.92 | 0.43 ms | 51.6% |
| 89 | `MediaWiki\Config\GlobalVarConfig::has` | user | 95.8 | 192 ns | 768 ns | 70.4 µs | 29.7 µs | 3.97 | 0.43 ms | 51.8% |
| 90 | `is_ssl` | user | 120.0 | 192 ns | 3.1 µs | 31.9 µs | 69.3 µs | 8.64 | 0.43 ms | 52.0% |
| 91 | `{closure:wp_is_numeric_array():5388}` † | user | 1,219.7 | 24 ns | 192 ns | 32.0 µs | 91.8 µs | 12.88 | 0.43 ms | 52.2% |
| 92 | `LocalisationCache::getSubitem` | user | 56.7 | 768 ns | 3.1 µs | 5.2 ms | 16.4 ms | 3.26 | 0.42 ms | 52.4% |
| 93 | `Wikimedia\Rdbms\Database::commenceCriticalSection` | user | 58.5 | 3.1 µs | 6.1 µs | 95.1 µs | 286.0 µs | 9.83 | 0.42 ms | 52.5% |
| 94 | `error_reporting` | built-in | 61.4 | 192 ns | 1.5 µs | 31.6 µs | 43.3 µs | 7.62 | 0.42 ms | 52.7% |
| 95 | `esc_url` | user | 54.2 | 6.1 µs | 24.6 µs | 57.3 µs | 369.1 µs | 27.50 | 0.42 ms | 52.9% |
| 96 | `MediaWiki\Settings\Config\GlobalConfigBuilder::setMulti` | user | 0.4 | 3.1 µs | 12.3 µs | 262.5 µs | 1.2 ms | 27.25 | 0.42 ms | 53.1% |
| 97 | `MediaWiki\HookContainer\HookContainer::run` | user | 60.6 | 768 ns | 3.1 µs | 356.1 µs | 1.9 ms | 4.00 | 0.41 ms | 53.3% |
| 98 | `MapCacheLRU::ping` | user | 118.5 | 192 ns | 768 ns | 32.5 µs | 38.9 µs | 12.22 | 0.40 ms | 53.5% |
| 99 | `WP_Theme_JSON::get_block_element_selectors` | user | 27.8 | 12.3 µs | 49.2 µs | 69.9 µs | 1.3 ms | 6.16 | 0.39 ms | 53.6% |
| 100 | `Wikimedia\Rdbms\Database::query` | user | 27.2 | 196.6 µs | 393.2 µs | 10.2 ms | 3.6 ms | 6.11 | 0.39 ms | 53.8% |
| 101 | `json_decode` | built-in | 30.5 | 1.5 µs | 3.1 µs | 1.3 ms | 582.3 µs | 1.55 | 0.39 ms | 54.0% |
| 102 | `MediaWiki\HookContainer\HookContainer::getHandlers` | user | 60.8 | 192 ns | 768 ns | 343.4 µs | 1.9 ms | 3.41 | 0.38 ms | 54.1% |
| 103 | `strspn` | built-in | 1,161.8 | 48 ns | 192 ns | 28.9 µs | 68.5 µs | 3.61 | 0.38 ms | 54.3% |
| 104 | `WP_Query::get_posts` | user | 1.2 | 786.4 µs | 3.1 ms | 9.6 ms | 14.6 ms | 7.13 | 0.37 ms | 54.5% |
| 105 | `MessageCache::getMsgFromNamespace` | user | 31.1 | 24.6 µs | 786.4 µs | 19.9 ms | 49.6 ms | 6.69 | 0.36 ms | 54.6% |
| 106 | `WP_Dependencies::get_data` | user | 294.2 | 96 ns | 768 ns | 32.2 µs | 103.9 µs | 9.27 | 0.36 ms | 54.8% |
| 107 | `WP_User::has_cap` | user | 56.8 | 6.1 µs | 49.2 µs | 472.9 µs | 1.3 ms | C ≈ 0 | 0.36 ms | 54.9% |
| 108 | `implode` | built-in | 1,828.2 | 48 ns | 192 ns | 780.3 µs | 65.6 µs | 2.30 | 0.36 ms | 55.1% |
| 109 | `WP_Block_Type::set_props` | user | 41.8 | 3.1 µs | 24.6 µs | 66.1 µs | 108.7 µs | 4.83 | 0.35 ms | 55.2% |
| 110 | `WP_Dependencies::recurse_deps` | user | 901.8 | 48 ns | 192 ns | 107.6 µs | 373.9 µs | 23.00 | 0.35 ms | 55.4% |
| 111 | `array_walk_recursive` | built-in | 29.3 | 1.5 µs | 6.1 µs | 71.5 µs | 198.5 µs | 44.50 | 0.35 ms | 55.5% |
| 112 | `MediaWiki\Parser\ParserOptions::getOption` | user | — | 1.5 µs | — | 64.4 µs | — | C ≈ 0 | 0.34 ms | 55.7% |
| 113 | `WP_Dependencies::add` | user | 167.4 | 384 ns | 3.1 µs | 48.6 µs | 81.5 µs | 5.20 | 0.34 ms | 55.8% |
| 114 | `add_filter` | user | 379.0 | 768 ns | 3.1 µs | 56.2 µs | 474.1 µs | 5.94 | 0.34 ms | 56.0% |
| 115 | `wptexturize` | user | 19.2 | 6.1 µs | 24.6 µs | 454.8 µs | 279.7 µs | 17.80 | 0.34 ms | 56.1% |
| 116 | `MediaWiki\HookContainer\HookRunner::onMessageCache__get` | user | 31.1 | 1.5 µs | 6.1 µs | 29.0 µs | 59.6 µs | 28.67 | 0.33 ms | 56.3% |
| 117 | `Wikimedia\Rdbms\MysqliResultWrapper::doNumRows` | user | 29.7 | 384 ns | 1.5 µs | 26.9 µs | 45.4 µs | C ≈ 0 | 0.33 ms | 56.4% |
| 118 | `MediaWiki\Parser\ParserOutput::setLimitReportData` | user | — | 1.5 µs | — | 32.4 µs | — | 21.50 | 0.33 ms | 56.6% |
| 119 | `MediaWiki\Parser\Parser::lock` | user | — | 12.3 µs | — | 65.8 µs | — | 28.00 | 0.32 ms | 56.7% |
| 120 | `WP_Block_Parser::proceed` | user | 34.7 | 3.1 µs | 12.3 µs | 82.9 µs | 117.9 µs | 11.12 | 0.32 ms | 56.8% |
| 121 | `LCStoreDB::get` | user | 25.3 | 393.2 µs | 786.4 µs | 2.7 ms | 8.1 ms | 5.94 | 0.32 ms | 57.0% |
| 122 | `WP_Scripts::do_item` | user | 34.0 | 6.1 µs | 49.2 µs | 2.7 ms | 15.0 ms | 8.18 | 0.32 ms | 57.1% |
| 123 | `Wikimedia\Rdbms\Platform\SQLPlatform::tableName` | user | 54.5 | 6.1 µs | 24.6 µs | 179.2 µs | 209.1 µs | 4.76 | 0.32 ms | 57.3% |
| 124 | `is_serialized` | user | 436.6 | 192 ns | 1.5 µs | 61.5 µs | 195.7 µs | 9.78 | 0.32 ms | 57.4% |
| 125 | `Wikimedia\Rdbms\Platform\SQLPlatform::extractTableNameComponents` | user | 54.6 | 1.5 µs | 6.1 µs | 165.5 µs | 88.9 µs | 12.14 | 0.31 ms | 57.5% |
| 126 | `Wikimedia\RemexHtml\Serializer\Serializer::characters` | user | — | 6.1 µs | — | 75.3 µs | — | 14.00 | 0.31 ms | 57.7% |
| 127 | `Exception::getTraceAsString` | built-in | — | 6.1 µs | — | 34.6 µs | — | 5.81 | 0.31 ms | 57.8% |
| 128 | `MediaWiki\Message\Message::__construct` | user | 31.2 | 1.5 µs | 6.1 µs | 36.5 µs | 58.3 µs | 8.00 | 0.31 ms | 57.9% |
| 129 | `WP_Post_Type::set_props` | user | 11.5 | 12.3 µs | 49.2 µs | 180.9 µs | 894.1 µs | 6.50 | 0.31 ms | 58.1% |
| 130 | `MediaWiki\Parser\Parser::internalParse` | user | — | 393.2 µs | — | 7.9 ms | — | C ≈ 0 | 0.30 ms | 58.2% |
| 131 | `MediaWiki\Message\Message::replaceParameters` | user | 62.1 | 384 ns | 1.5 µs | 736.3 µs | 38.1 µs | 4.00 | 0.30 ms | 58.3% |
| 132 | `Wikimedia\Rdbms\TransactionManager::recordQueryCompletion` | user | 27.4 | 6.1 µs | 12.3 µs | 177.1 µs | 134.8 µs | 11.71 | 0.30 ms | 58.5% |
| 133 | `current` | built-in | 615.3 | 48 ns | 384 ns | 28.0 µs | 41.2 µs | 3.88 | 0.30 ms | 58.6% |
| 134 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::dispatcherCurrentNode` | user | — | 192 ns | — | 26.9 µs | — | 6.29 | 0.30 ms | 58.7% |
| 135 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::startDocument` | user | — | 12.3 µs | — | 228.8 µs | — | 38.00 | 0.30 ms | 58.8% |
| 136 | `array_map` | built-in | 49.5 | 384 ns | 1.5 µs | 1.8 ms | 4.5 ms | 6.69 | 0.30 ms | 59.0% |
| 137 | `WP_Theme_JSON::get_valid_block_style_variations` | user | 13.7 | 6.1 µs | 24.6 µs | 80.6 µs | 107.9 µs | 3.61 | 0.29 ms | 59.1% |
| 138 | `MediaWiki\Parser\Parser::makeLimitReport` | user | — | 98.3 µs | — | 297.0 µs | — | 37.00 | 0.29 ms | 59.2% |
| 139 | `Wikimedia\Services\ServiceContainer::createService` | user | 11.4 | 24.6 µs | 196.6 µs | 2.0 ms | 8.4 ms | 4.43 | 0.29 ms | 59.4% |
| 140 | `preg_split` | built-in | 37.8 | 384 ns | 1.5 µs | 79.0 µs | 43.5 µs | 3.40 | 0.29 ms | 59.5% |
| 141 | `MediaWiki\Html\Html::openElement` | user | — | 3.1 µs | — | 85.9 µs | — | 72.00 | 0.28 ms | 59.6% |
| 142 | `DOMDocument::registerNodeClass` | built-in | — | 768 ns | — | 50.4 µs | — | 8.00 | 0.28 ms | 59.7% |
| 143 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::stopParsing` | user | — | 6.1 µs | — | 47.4 µs | — | 9.75 | 0.28 ms | 59.8% |
| 144 | `MediaWiki\OutputTransform\OutputTransformPipeline::run` | user | — | 196.6 µs | — | 114.0 ms | — | 12.50 | 0.28 ms | 60.0% |
| 145 | `WP_HTML_Tag_Processor::set_attribute` | user | 40.1 | 3.1 µs | 24.6 µs | 62.8 µs | 398.9 µs | 7.27 | 0.28 ms | 60.1% |
| 146 | `Wikimedia\ObjectCache\BagOStuff::makeKeyInternal` | user | 51.6 | 3.1 µs | 6.1 µs | 202.3 µs | 57.5 µs | 5.53 | 0.27 ms | 60.2% |
| 147 | `Wikimedia\Rdbms\Platform\SQLPlatform::makeList` | user | 28.3 | 12.3 µs | 24.6 µs | 821.4 µs | 3.1 ms | 2.62 | 0.27 ms | 60.3% |
| 148 | `Wikimedia\RequestTimeout\CriticalSectionProvider::scopedEnter` | user | 58.2 | 1.5 µs | 3.1 µs | 90.5 µs | 254.8 µs | 2.79 | 0.27 ms | 60.4% |
| 149 | `get_post_type_labels` | user | 11.5 | 6.1 µs | 49.2 µs | 151.6 µs | 788.9 µs | C ≈ 0 | 0.27 ms | 60.6% |
| 150 | `{closure:register_core_block_style_handles():97}` † | user | 41.3 | 3.1 µs | 12.3 µs | 1.1 ms | 121.6 µs | 7.62 | 0.27 ms | 60.7% |
| 151 | `WP_Font_Face_Resolver::to_kebab_case` | user | 54.3 | 6.1 µs | 49.2 µs | 42.8 µs | 228.6 µs | 8.44 | 0.27 ms | 60.8% |
| 152 | `WP_HTML_Tag_Processor::after_tag` | user | 144.0 | 192 ns | 3.1 µs | 32.4 µs | 83.0 µs | 12.17 | 0.27 ms | 60.9% |
| 153 | `Wikimedia\Rdbms\DatabaseDomain::getId` | user | 303.1 | 96 ns | 192 ns | 27.4 µs | 110.6 µs | 3.44 | 0.26 ms | 61.0% |
| 154 | `Wikimedia\RemexHtml\Serializer\Serializer::insertElement` | user | — | 1.5 µs | — | 33.2 µs | — | 5.06 | 0.26 ms | 61.1% |
| 155 | `_get_custom_object_labels` | user | 17.3 | 3.1 µs | 12.3 µs | 42.1 µs | 82.6 µs | 6.00 | 0.26 ms | 61.2% |
| 156 | `WP_Object_Cache::is_valid_key` | user | 657.6 | 192 ns | 768 ns | 150.4 µs | 48.2 µs | 8.11 | 0.26 ms | 61.4% |
| 157 | `Wikimedia\Rdbms\Platform\SQLPlatform::tableNamesWithIndexClauseOrJOIN` | user | 26.6 | 24.6 µs | 49.2 µs | 194.6 µs | 555.6 µs | 3.78 | 0.26 ms | 61.5% |
| 158 | `Wikimedia\RequestTimeout\CriticalSectionScope::exit` | user | 58.2 | 1.5 µs | 3.1 µs | 32.2 µs | 66.7 µs | 65.00 | 0.26 ms | 61.6% |
| 159 | `MediaWiki\Title\MediaWikiTitleCodec::splitTitleString` | user | 0.6 | 24.6 µs | 49.2 µs | 615.5 µs | 734.5 µs | 7.30 | 0.25 ms | 61.7% |
| 160 | `block_has_support` | user | 513.5 | 96 ns | 384 ns | 34.0 µs | 41.9 µs | 5.85 | 0.25 ms | 61.8% |
| 161 | `Wikimedia\Rdbms\DatabaseMySQL::doSelectDomain` | user | 29.8 | 3.1 µs | 6.1 µs | 34.7 µs | 81.6 µs | 6.64 | 0.25 ms | 61.9% |
| 162 | `maybe_unserialize` | user | 436.5 | 384 ns | 3.1 µs | 214.6 µs | 597.2 µs | 5.13 | 0.25 ms | 62.0% |
| 163 | `Wikimedia\Rdbms\Platform\SQLPlatform::qualifiedTableComponents` | user | 54.6 | 3.1 µs | 12.3 µs | 172.1 µs | 134.2 µs | 3.35 | 0.24 ms | 62.1% |
| 164 | `Wikimedia\ScopedCallback::consume` | user | 12.0 | 1.5 µs | 6.1 µs | 490.9 µs | 1.8 ms | C ≈ 0 | 0.24 ms | 62.2% |
| 165 | `WP_Dependencies::all_deps` | user | 26.9 | 3.1 µs | 24.6 µs | 971.3 µs | 3.9 ms | 6.00 | 0.24 ms | 62.3% |
| 166 | `WP_Theme_JSON::prepend_to_selector` | user | 361.9 | 192 ns | 1.5 µs | 41.7 µs | 89.2 µs | 3.61 | 0.24 ms | 62.4% |
| 167 | `register_core_block_style_handles` | user | 0.4 | 1.6 ms | 24.6 µs | 3.8 ms | 20.8 ms | 31.00 | 0.24 ms | 62.5% |
| 168 | `reset` | built-in | 56.0 | 192 ns | 768 ns | 30.9 µs | 31.0 µs | 6.00 | 0.24 ms | 62.6% |
| 169 | `MediaWiki\MediaWikiServices::getInstance` | user | 123.1 | 192 ns | 768 ns | 3.1 ms | 19.4 ms | 2.34 | 0.24 ms | 62.8% |
| 170 | `NOOP_Translations::translate` | user | 1,103.6 | 24 ns | 192 ns | 36.0 µs | 62.4 µs | 9.43 | 0.24 ms | 62.9% |
| 171 | `MediaWiki\Parser\LinkHolderArray::__destruct` | user | — | 3.1 µs | — | 32.8 µs | — | 3.90 | 0.23 ms | 63.0% |
| 172 | `MediaWiki\HookContainer\HookRunner::onMessagesPreLoad` | user | 24.9 | 1.5 µs | 6.1 µs | 31.0 µs | 74.1 µs | 20.00 | 0.23 ms | 63.1% |
| 173 | `MediaWiki\Message\Message::format` | user | 31.0 | 24.6 µs | 12.3 µs | 20.1 ms | 49.9 ms | 5.38 | 0.23 ms | 63.2% |
| 174 | `MediaWiki\Tidy\RemexCompatFormatter::element` | user | — | 3.1 µs | — | 41.8 µs | — | 4.56 | 0.23 ms | 63.3% |
| 175 | `Wikimedia\Timestamp\ConvertibleTimestamp::setTimestamp` | user | 1.2 | 12.3 µs | 49.2 µs | 78.9 µs | 177.6 µs | 12.40 | 0.23 ms | 63.4% |
| 176 | `sprintf` | built-in | 125.0 | 192 ns | 768 ns | 288.6 µs | 599.6 µs | 3.04 | 0.23 ms | 63.5% |
| 177 | `{closure} index.php:140` | user | — | — | — | — | — | 19.67 | 0.22 ms | 63.5% |
| 178 | `MediaWiki\Context\RequestContext::getLanguage` | user | 0.0 | 96 ns | 786.4 µs | 191.5 µs | 1.4 ms | 7.88 | 0.22 ms | 63.6% |
| 179 | `MediaWiki\Message\Message::params` | user | 31.2 | 768 ns | 1.5 µs | 30.0 µs | 37.1 µs | 7.11 | 0.22 ms | 63.7% |
| 180 | `MapCacheLRU::get` | user | 94.6 | 768 ns | 3.1 µs | 34.2 µs | 80.6 µs | 9.83 | 0.21 ms | 63.8% |
| 181 | `MediaWiki\Message\Message::setContext` | user | — | 1.5 µs | — | 26.9 µs | — | 54.00 | 0.21 ms | 63.9% |
| 182 | `Wikimedia\Rdbms\Platform\SQLPlatform::makeSelectOptions` | user | 26.6 | 3.1 µs | 6.1 µs | 29.5 µs | 67.9 µs | 5.82 | 0.21 ms | 64.0% |
| 183 | `add_query_arg` | user | 37.7 | 3.1 µs | 24.6 µs | 66.4 µs | 275.0 µs | 11.60 | 0.21 ms | 64.1% |
| 184 | `set_url_scheme` | user | 112.2 | 1.5 µs | 12.3 µs | 41.5 µs | 170.0 µs | 3.94 | 0.21 ms | 64.2% |
| 185 | `WP_Post::__construct` | user | 32.0 | 768 ns | 6.1 µs | 38.4 µs | 59.6 µs | 7.50 | 0.21 ms | 64.3% |
| 186 | `Wikimedia\Rdbms\Database::makeCommentedSql` | user | 27.4 | 3.1 µs | 6.1 µs | 39.0 µs | 148.7 µs | 14.00 | 0.21 ms | 64.4% |
| 187 | `Wikimedia\Rdbms\DatabaseDomain::__construct` | user | 92.4 | 768 ns | 1.5 µs | 30.9 µs | 49.7 µs | 3.74 | 0.21 ms | 64.5% |
| 188 | `{closure} WANObjectCache.php:1814` | user | — | — | — | — | — | 9.67 | 0.21 ms | 64.6% |
| 189 | `WP_Block_Supports::register_attributes` | user | 0.4 | 786.4 µs | 3.1 ms | 1.2 ms | 7.6 ms | 5.64 | 0.20 ms | 64.7% |
| 190 | `func_get_args` | built-in | 125.1 | 192 ns | 768 ns | 26.2 µs | 57.0 µs | 3.22 | 0.20 ms | 64.7% |
| 191 | `realpath` | built-in | 54.1 | 768 ns | 1.5 µs | 43.4 µs | 67.7 µs | 3.43 | 0.20 ms | 64.8% |
| 192 | `MapCacheLRU::has` | user | 151.6 | 192 ns | 384 ns | 22.3 µs | 39.9 µs | 2.67 | 0.20 ms | 64.9% |
| 193 | `MediaWiki\Message\Message::getLanguage` | user | 62.8 | 384 ns | 384 ns | 105.7 µs | 29.2 µs | 2.72 | 0.20 ms | 65.0% |
| 194 | `Wikimedia\ObjectCache\WANObjectCache::fetchKeys` | user | 0.8 | 12.3 µs | 49.2 µs | 937.7 µs | 2.9 ms | 4.33 | 0.20 ms | 65.1% |
| 195 | `Wikimedia\Rdbms\Platform\SQLPlatform::isQuotedIdentifier` | user | 163.7 | 384 ns | 1.5 µs | 31.6 µs | 71.0 µs | 3.50 | 0.20 ms | 65.2% |
| 196 | `MediaWiki\Parser\Parser::parse` | user | — | 786.4 µs | — | 10.1 ms | — | 13.25 | 0.20 ms | 65.3% |
| 197 | `MediaWiki\Parser\Sanitizer::normalizeCharReferences` | user | — | 1.5 µs | — | 26.5 µs | — | 17.33 | 0.20 ms | 65.3% |
| 198 | `WP_Taxonomy::set_props` | user | 5.8 | 12.3 µs | 49.2 µs | 198.2 µs | 914.0 µs | 25.50 | 0.20 ms | 65.4% |
| 199 | `Wikimedia\RemexHtml\TreeBuilder\Element::__construct` | user | — | 384 ns | — | 42.6 µs | — | 7.12 | 0.20 ms | 65.5% |
| 200 | `_WP_Dependency::__construct` | user | 167.2 | 96 ns | 768 ns | 48.0 µs | 48.4 µs | 3.58 | 0.20 ms | 65.6% |
| 201 | `wpdb::prepare` | user | 10.6 | 12.3 µs | 49.2 µs | 134.5 µs | 717.2 µs | 4.77 | 0.20 ms | 65.7% |
| 202 | `MediaWiki\Language\Language::needsGenderDistinction` | user | 0.4 | 3.1 µs | 12.3 µs | 4.7 ms | 2.2 ms | 13.00 | 0.19 ms | 65.8% |
| 203 | `MediaWiki\Parser\Preprocessor_Hash::addLiteral` | user | — | 768 ns | — | 19.6 µs | — | C ≈ 0 | 0.19 ms | 65.9% |
| 204 | `Wikimedia\Rdbms\Database::select` | user | 26.6 | 393.2 µs | 393.2 µs | 3.7 ms | 5.0 ms | 6.33 | 0.19 ms | 65.9% |
| 205 | `Wikimedia\RemexHtml\Serializer\Serializer::endTag` | user | — | 6.1 µs | — | 119.9 µs | — | 9.00 | 0.19 ms | 66.0% |
| 206 | `did_action` | user | 168.7 | 96 ns | 384 ns | 32.5 µs | 36.4 µs | 6.33 | 0.19 ms | 66.1% |
| 207 | `sanitize_title_with_dashes` | user | 8.7 | 6.1 µs | 49.2 µs | 69.2 µs | 205.4 µs | 25.00 | 0.19 ms | 66.2% |
| 208 | `MapCacheLRU::setField` | user | 24.9 | 3.1 µs | 6.1 µs | 42.1 µs | 147.0 µs | 6.22 | 0.19 ms | 66.3% |
| 209 | `Wikimedia\Rdbms\Platform\SQLPlatform::addIdentifierQuotes` | user | 29.0 | 1.5 µs | 3.1 µs | 33.5 µs | 52.2 µs | 5.70 | 0.19 ms | 66.4% |
| 210 | `Wikimedia\Stats\StatsUtils::normalizeString` | user | 28.9 | 1.5 µs | 3.1 µs | 29.6 µs | 54.1 µs | 6.88 | 0.19 ms | 66.4% |
| 211 | `Wikimedia\Timestamp\ConvertibleTimestamp::getTimestamp` | user | 1.2 | 6.1 µs | 24.6 µs | 41.5 µs | 73.7 µs | 6.88 | 0.19 ms | 66.5% |
| 212 | `wpdb::query` | user | 11.2 | 196.6 µs | 393.2 µs | 9.2 ms | 25.4 ms | 16.67 | 0.19 ms | 66.6% |
| 213 | `is_file` | built-in | 4.4 | 1.5 µs | 6.1 µs | 74.2 µs | 154.5 µs | 2.12 | 0.18 ms | 66.7% |
| 214 | `mysqli_result::fetch_array` | built-in | 25.3 | 1.5 µs | 1.5 µs | 133.2 µs | 93.1 µs | 2.64 | 0.18 ms | 66.8% |
| 215 | `usort` | built-in | 24.6 | 768 ns | 6.1 µs | 1.1 ms | 3.6 ms | 7.57 | 0.18 ms | 66.8% |
| 216 | `MediaWiki\Parser\BlockLevelPass::execute` | user | — | 24.6 µs | — | 106.2 µs | — | 23.50 | 0.18 ms | 66.9% |
| 217 | `Wikimedia\Rdbms\DatabaseMySQL::mysqlRealEscapeString` | user | 63.1 | 768 ns | 3.1 µs | 34.8 µs | 56.3 µs | 46.00 | 0.18 ms | 67.0% |
| 218 | `Wikimedia\Rdbms\TransactionProfiler::isAboveThreshold` | user | 54.9 | 384 ns | 1.5 µs | 23.9 µs | 42.0 µs | 7.43 | 0.18 ms | 67.1% |
| 219 | `Wikimedia\Stats\Metrics\BaseMetric::getLabelValues` | user | 5.5 | 1.5 µs | 6.1 µs | 26.5 µs | 56.3 µs | 5.50 | 0.18 ms | 67.2% |
| 220 | `file_exists` | built-in | 68.1 | 1.5 µs | 3.1 µs | 1.3 ms | 175.4 µs | 1.78 | 0.18 ms | 67.2% |
| 221 | `sanitize_post` | user | 2.5 | 3.1 µs | 98.3 µs | 330.9 µs | 761.9 µs | C ≈ 0 | 0.18 ms | 67.3% |
| 222 | `wp_render_layout_support_flag` | user | — | 1.5 µs | — | 8.4 ms | — | 8.50 | 0.18 ms | 67.4% |
| 223 | `WP_Block_Metadata_Registry::get_metadata` | user | 41.4 | 1.5 µs | 6.1 µs | 42.0 µs | 112.0 µs | 12.00 | 0.18 ms | 67.5% |
| 224 | `Wikimedia\Rdbms\DatabaseMySQL::lastErrno` | user | 26.9 | 384 ns | 1.5 µs | 25.1 µs | 39.5 µs | 45.00 | 0.18 ms | 67.5% |
| 225 | `Wikimedia\Rdbms\LoadBalancer::assertConnectionDomain` | user | 30.2 | 6.1 µs | 24.6 µs | 66.4 µs | 250.5 µs | 6.50 | 0.18 ms | 67.6% |
| 226 | `mysqli_fetch_object` | built-in | 77.0 | 192 ns | 1.5 µs | 35.8 µs | 41.3 µs | 4.38 | 0.18 ms | 67.7% |
| 227 | `WP_Block_Parser::next_token` | user | 34.7 | 1.5 µs | 6.1 µs | 74.2 µs | 69.4 µs | 6.38 | 0.17 ms | 67.8% |
| 228 | `WP_Theme::__construct` | user | 16.7 | 6.1 µs | 24.6 µs | 257.0 µs | 707.0 µs | 3.53 | 0.17 ms | 67.8% |
| 229 | `Wikimedia\Rdbms\Database::selectField` | user | 25.3 | 393.2 µs | 393.2 µs | 1.3 ms | 2.4 ms | 3.15 | 0.17 ms | 67.9% |
| 230 | `Wikimedia\RemexHtml\Serializer\Serializer::serializeNode` | user | — | 6.1 µs | — | 117.8 µs | — | 44.00 | 0.17 ms | 68.0% |
| 231 | `{closure} index.php:133` | user | — | — | — | — | — | 15.33 | 0.17 ms | 68.1% |
| 232 | `FileContentsHasher::getFileContentsHashInternal` | user | 43.4 | 24.6 µs | 49.2 µs | 1.5 ms | 1.1 ms | C ≈ 0 | 0.17 ms | 68.1% |
| 233 | `MediaWiki\OutputTransform\ContentTextTransformStage::transform` | user | — | 6.1 µs | — | 63.5 ms | — | 22.00 | 0.17 ms | 68.2% |
| 234 | `Symfony\Component\Yaml\Parser::doParse` | user | — | 98.3 µs | — | 11.8 ms | — | 6.25 | 0.17 ms | 68.3% |
| 235 | `WP_HTML_Tag_Processor::skip_script_data` | user | 44.1 | 3.1 µs | 24.6 µs | 1.7 ms | 7.3 ms | 2.83 | 0.17 ms | 68.4% |
| 236 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::endDocument` | user | — | 12.3 µs | — | 63.3 µs | — | 22.00 | 0.17 ms | 68.4% |
| 237 | `array_unique` | built-in | 142.4 | 48 ns | 192 ns | 44.1 µs | 41.1 µs | 3.10 | 0.17 ms | 68.5% |
| 238 | `get_post` | user | 67.3 | 768 ns | 6.1 µs | 421.1 µs | 986.1 µs | 4.23 | 0.17 ms | 68.6% |
| 239 | `get_taxonomy_labels` | user | 5.8 | 6.1 µs | 49.2 µs | 119.5 µs | 695.4 µs | C ≈ 0 | 0.17 ms | 68.7% |
| 240 | `LightnCandy\Runtime::v` | user | — | 768 ns | — | 30.4 µs | — | 3.93 | 0.16 ms | 68.7% |
| 241 | `MediaWiki\Language\Language::lcfirst` | user | 24.9 | 768 ns | 3.1 µs | 33.8 µs | 165.6 µs | 14.67 | 0.16 ms | 68.8% |
| 242 | `WP_Theme_JSON::compute_style_properties` | user | 2.8 | 49.2 µs | 196.6 µs | 138.4 µs | 637.1 µs | 21.50 | 0.16 ms | 68.9% |
| 243 | `Wikimedia\Rdbms\Database::addQuotes` | user | 64.3 | 1.5 µs | 6.1 µs | 61.3 µs | 94.6 µs | 11.25 | 0.16 ms | 68.9% |
| 244 | `Wikimedia\Rdbms\LoadBalancer::getConnectionInternal` | user | 30.0 | 24.6 µs | 98.3 µs | 2.2 ms | 11.1 ms | 4.42 | 0.16 ms | 69.0% |
| 245 | `_wp_filter_build_unique_id` | user | 436.4 | 24 ns | 192 ns | 39.1 µs | 255.4 µs | 14.67 | 0.16 ms | 69.1% |
| 246 | `generate_block_asset_handle` | user | 83.5 | 768 ns | 3.1 µs | 40.5 µs | 64.8 µs | C ≈ 0 | 0.16 ms | 69.2% |
| 247 | `MediaWiki\Parser\Parser::finalizeHeadings` | user | — | 196.6 µs | — | 1.1 ms | — | 9.00 | 0.16 ms | 69.2% |
| 248 | `MediaWiki\Parser\Parser::handleTables` | user | — | 12.3 µs | — | 48.0 µs | — | 41.00 | 0.16 ms | 69.3% |
| 249 | `MediaWiki\Parser\ParserOptions::optionUsed` | user | — | 768 ns | — | 31.5 µs | — | 11.00 | 0.16 ms | 69.4% |
| 250 | `RecursiveDirectoryIterator::hasChildren` | built-in | 32.4 | 48 ns | 3.1 µs | 22.9 µs | 39.1 µs | C ≈ 0 | 0.16 ms | 69.4% |
| 251 | `WP_Dependencies::query` | user | 1,022.4 | 384 ns | 1.5 µs | 110.7 µs | 380.2 µs | 1.93 | 0.16 ms | 69.5% |
| 252 | `WP_Font_Face_Resolver::convert_font_face_properties` | user | 8.4 | 49.2 µs | 393.2 µs | 884.9 µs | 7.6 ms | 21.00 | 0.16 ms | 69.6% |
| 253 | `Wikimedia\RemexHtml\Serializer\HtmlFormatter::characters` | user | — | 1.5 µs | — | 67.0 µs | — | 14.33 | 0.16 ms | 69.6% |
| 254 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::appropriatePlace` | user | — | 192 ns | — | 24.9 µs | — | 7.67 | 0.16 ms | 69.7% |
| 255 | `array_diff` | built-in | 52.2 | 192 ns | 1.5 µs | 53.8 µs | 58.8 µs | 2.08 | 0.16 ms | 69.8% |
| 256 | `wp_migrate_old_typography_shape` | user | 55.6 | 384 ns | 1.5 µs | 37.3 µs | 40.2 µs | 4.08 | 0.16 ms | 69.8% |
| 257 | `Psr\Log\AbstractLogger::debug` | user | 33.9 | 1.5 µs | 3.1 µs | 30.5 µs | 58.8 µs | 4.55 | 0.16 ms | 69.9% |
| 258 | `WP_List_Util::filter` | user | 13.2 | 384 ns | 6.1 µs | 122.4 µs | 154.6 µs | 4.55 | 0.16 ms | 70.0% |
| 259 | `Wikimedia\ObjectCache\WANObjectCache::getCurrentTime` | user | 6.1 | 384 ns | 1.5 µs | 27.4 µs | 27.0 µs | 14.00 | 0.16 ms | 70.1% |
| 260 | `Wikimedia\Rdbms\LoadBalancer::getServerConnection` | user | 30.0 | 24.6 µs | 98.3 µs | 2.2 ms | 11.0 ms | 4.55 | 0.16 ms | 70.1% |
| 261 | `Wikimedia\Rdbms\Query::__construct` | user | 27.4 | 1.5 µs | 3.1 µs | 30.6 µs | 33.8 µs | 20.50 | 0.16 ms | 70.2% |
| 262 | `{closure} BagOStuff.php:217` | user | — | — | — | — | — | 8.80 | 0.16 ms | 70.3% |
| 263 | `MediaWiki\Html\Html::dropDefaults` | user | — | 384 ns | — | 21.1 µs | — | 7.33 | 0.15 ms | 70.3% |
| 264 | `MediaWiki\Parser\ParserOutput::getTimes` | user | 0.1 | 6.1 µs | 12.3 µs | 36.0 µs | 56.9 µs | 20.00 | 0.15 ms | 70.4% |
| 265 | `MessageCache::isMainCacheable` | user | 24.9 | 196.6 µs | 786.4 µs | 4.3 ms | 16.5 ms | 5.75 | 0.15 ms | 70.5% |
| 266 | `WP_HTML_Tag_Processor::class_name_updates_to_attributes_updates` | user | 168.8 | 48 ns | 192 ns | 68.9 µs | 98.3 µs | 10.50 | 0.15 ms | 70.5% |
| 267 | `_wp_menu_output` | user | 0.2 | 786.4 µs | 6.3 ms | 2.0 ms | 10.1 ms | C ≈ 0 | 0.15 ms | 70.6% |
| 268 | `array_diff_key` | built-in | 23.3 | 768 ns | 3.1 µs | 70.1 µs | 50.2 µs | 2.81 | 0.15 ms | 70.7% |
| 269 | `htmlspecialchars` | built-in | 7.5 | 384 ns | 1.5 µs | 2.7 ms | 31.4 µs | 2.23 | 0.15 ms | 70.7% |
| 270 | `stripos` | built-in | 111.6 | 96 ns | 384 ns | 25.4 µs | 910.5 µs | 4.45 | 0.15 ms | 70.8% |
| 271 | `wp_check_invalid_utf8` | user | 138.5 | 384 ns | 1.5 µs | 62.0 µs | 294.0 µs | 8.60 | 0.15 ms | 70.9% |
| 272 | `FileContentsHasher::{closure:FileContentsHasher::getFileContentsHashInternal():71}` † | user | 43.4 | 384 ns | 24.6 µs | 28.7 ms | 1.0 ms | 6.08 | 0.15 ms | 70.9% |
| 273 | `MediaWiki\ResourceLoader\ResourceLoader::getModule` | user | 41.3 | 192 ns | 768 ns | 182.3 µs | 4.6 ms | 10.25 | 0.15 ms | 71.0% |
| 274 | `MediaWiki\Skin\SkinComponentLink::makeLink` | user | — | 196.6 µs | — | 5.1 ms | — | 6.29 | 0.15 ms | 71.0% |
| 275 | `WP_Term_Query::get_terms` | user | 1.2 | 196.6 µs | 786.4 µs | 1.4 ms | 3.9 ms | 6.29 | 0.15 ms | 71.1% |
| 276 | `Wikimedia\Rdbms\Database::handleErroredQuery` | user | 27.4 | 384 ns | 1.5 µs | 22.5 µs | 44.3 µs | 13.33 | 0.15 ms | 71.2% |
| 277 | `register_block_style_handle` | user | 83.5 | 1.5 µs | 12.3 µs | 387.2 µs | 1.9 ms | 10.25 | 0.15 ms | 71.2% |
| 278 | `{closure:wp_enqueue_command_palette_assets():3512}` † | user | 10.6 | 3.1 µs | 24.6 µs | 37.2 µs | 450.5 µs | 123.25 | 0.14 ms | 71.3% |
| 279 | `LocalisationCache::getSubitemWithSource` | user | 31.1 | 1.5 µs | 3.1 µs | 5.2 ms | 69.6 µs | 4.00 | 0.14 ms | 71.4% |
| 280 | `WP_Theme_JSON::unwrap_shared_block_style_variations` | user | 13.7 | 192 ns | 768 ns | 68.5 µs | 286.0 µs | 5.00 | 0.14 ms | 71.4% |
| 281 | `Wikimedia\Rdbms\LBFactory::getReplicaDatabase` | user | 29.0 | 12.3 µs | 49.2 µs | 62.8 µs | 979.0 µs | 13.00 | 0.14 ms | 71.5% |
| 282 | `Wikimedia\RemexHtml\Serializer\Serializer::interpretPlacement` | user | — | 192 ns | — | 20.0 µs | — | 13.00 | 0.14 ms | 71.6% |
| 283 | `Wikimedia\ScopedCallback::__construct` | user | 16.6 | 384 ns | 1.5 µs | 43.6 µs | 37.0 µs | 5.50 | 0.14 ms | 71.6% |
| 284 | `__` | user | 522.9 | 768 ns | 3.1 µs | 52.5 µs | 162.6 µs | 2.16 | 0.14 ms | 71.7% |
| 285 | `get_theme_root` | user | 119.3 | 384 ns | 6.1 µs | 55.1 µs | 186.9 µs | 4.27 | 0.14 ms | 71.7% |
| 286 | `safecss_filter_attr` | user | 2.6 | 6.1 µs | 24.6 µs | 67.6 µs | 78.6 µs | 19.00 | 0.14 ms | 71.8% |
| 287 | `WP_Block_Parser::add_inner_block` | user | 12.9 | 768 ns | 6.1 µs | 35.1 µs | 71.2 µs | 6.83 | 0.14 ms | 71.9% |
| 288 | `WP_HTML_Tag_Processor::apply_attributes_updates` | user | 24.4 | 3.1 µs | 12.3 µs | 341.0 µs | 180.0 µs | 3.69 | 0.14 ms | 71.9% |
| 289 | `WP_Scripts::set_group` | user | 132.6 | 192 ns | 1.5 µs | 37.6 µs | 127.4 µs | 6.00 | 0.14 ms | 72.0% |
| 290 | `WP_Theme_JSON::convert_custom_properties` | user | 235.9 | 384 ns | 1.5 µs | 110.8 µs | 1.2 ms | C ≈ 0 | 0.14 ms | 72.0% |
| 291 | `WP_Theme_JSON_Resolver::get_style_variations` | user | 0.7 | 3.1 ms | 12.6 ms | 13.1 ms | 77.1 ms | 18.50 | 0.14 ms | 72.1% |
| 292 | `Wikimedia\Rdbms\Database::getCacheSetOptions` | user | 3.1 | 49.2 µs | 196.6 µs | 2.1 ms | 4.2 ms | 3.92 | 0.14 ms | 72.2% |
| 293 | `Wikimedia\Rdbms\LoadBalancer::resolveDomainInstance` | user | 60.6 | 384 ns | 1.5 µs | 30.0 µs | 38.4 µs | 6.83 | 0.14 ms | 72.2% |
| 294 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::__construct` | user | — | 1.5 µs | — | 62.6 µs | — | 8.00 | 0.14 ms | 72.3% |
| 295 | `wp_kses_normalize_entities` | user | 45.2 | 1.5 µs | 6.1 µs | 52.8 µs | 106.5 µs | C ≈ 0 | 0.14 ms | 72.3% |
| 296 | `MediaWiki\Html\HtmlHelper::modifyElements` | user | — | 196.6 µs | — | 51.5 ms | — | 35.00 | 0.14 ms | 72.4% |
| 297 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::insertCharacters` | user | — | 6.1 µs | — | 78.2 µs | — | 9.50 | 0.14 ms | 72.5% |
| 298 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::insertForeign` | user | — | 6.1 µs | — | 73.7 µs | — | 9.50 | 0.14 ms | 72.5% |
| 299 | `get_object_vars` | built-in | 55.4 | 96 ns | 1.5 µs | 36.5 µs | 37.7 µs | 18.00 | 0.14 ms | 72.6% |
| 300 | `is_admin` | user | 100.4 | 96 ns | 768 ns | 32.4 µs | 41.7 µs | 6.67 | 0.14 ms | 72.6% |
| 301 | `{closure} HtmlHelperTrait.php:33` | user | — | — | — | — | — | 12.33 | 0.14 ms | 72.7% |
| 302 | `ArrayIterator::__construct` | built-in | 0.1 | 384 ns | 3.1 µs | 4.6 µs | 16.4 µs | C ≈ 0 | 0.13 ms | 72.8% |
| 303 | `Symfony\Component\Yaml\Inline::evaluateScalar` | user | — | 1.5 µs | — | 21.6 µs | — | 17.50 | 0.13 ms | 72.8% |
| 304 | `Wikimedia\ObjectCache\WANObjectCache::setMainValue` | user | 3.4 | 12.3 µs | 49.2 µs | 41.8 µs | 180.7 µs | 9.25 | 0.13 ms | 72.9% |
| 305 | `Wikimedia\Rdbms\DatabaseDomain::isCompatible` | user | 30.2 | 3.1 µs | 12.3 µs | 35.7 µs | 151.7 µs | 7.60 | 0.13 ms | 72.9% |
| 306 | `Wikimedia\Rdbms\LoadBalancer::enforceConnectionFlags` | user | 30.2 | 768 ns | 3.1 µs | 36.4 µs | 165.7 µs | 9.25 | 0.13 ms | 73.0% |
| 307 | `Wikimedia\Rdbms\LoadBalancer::sanitizeConnectionFlags` | user | 30.0 | 384 ns | 1.5 µs | 30.6 µs | 92.5 µs | 17.50 | 0.13 ms | 73.0% |
| 308 | `Wikimedia\RemexHtml\TreeBuilder\CachingStack::isInButtonScope` | user | — | 384 ns | — | 22.5 µs | — | 34.00 | 0.13 ms | 73.1% |
| 309 | `Wikimedia\ScopedCallback::__destruct` | user | 16.6 | 768 ns | 3.1 µs | 530.1 µs | 1.9 ms | 7.60 | 0.13 ms | 73.2% |
| 310 | `array_merge` | built-in | 1,492.0 | 96 ns | 384 ns | 145.9 µs | 66.3 µs | 1.32 | 0.13 ms | 73.2% |
| 311 | `wp_default_scripts` | user | 0.4 | 786.4 µs | 3.1 ms | 1.3 ms | 7.0 ms | 34.00 | 0.13 ms | 73.3% |
| 312 | `MapCacheLRU::hasField` | user | 62.3 | 1.5 µs | 3.1 µs | 35.4 µs | 63.7 µs | 2.03 | 0.13 ms | 73.3% |
| 313 | `MediaWiki\Message\Message::transformText` | user | 0.7 | 3.1 µs | 6.1 µs | 10.4 ms | 63.1 µs | C ≈ 0 | 0.13 ms | 73.4% |
| 314 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::useSegmentationWrapper` | user | 48.3 | 384 ns | 1.5 µs | 34.7 µs | 44.8 µs | 33.00 | 0.13 ms | 73.4% |
| 315 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::characters` | user | — | 12.3 µs | — | 101.1 µs | — | 9.00 | 0.13 ms | 73.5% |
| 316 | `Wikimedia\RemexHtml\TreeBuilder\InBody::characters` | user | — | 6.1 µs | — | 98.4 µs | — | 11.67 | 0.13 ms | 73.6% |
| 317 | `wp_default_packages_scripts` | user | 0.4 | 98.3 µs | 786.4 µs | 231.0 µs | 1.5 ms | 7.40 | 0.13 ms | 73.6% |
| 318 | `wp_kses_no_null` | user | 59.4 | 768 ns | 3.1 µs | 33.7 µs | 45.3 µs | C ≈ 0 | 0.13 ms | 73.7% |
| 319 | `wpdb::flush` | user | 11.2 | 1.5 µs | 6.1 µs | 47.6 µs | 197.9 µs | 17.00 | 0.13 ms | 73.7% |
| 320 | `MediaWiki\Logger\LegacyLogger::log` | user | 34.8 | 768 ns | 3.1 µs | 30.1 µs | 74.6 µs | 3.38 | 0.12 ms | 73.8% |
| 321 | `MediaWiki\Parser\Parser::internalParseHalfParsed` | user | — | 196.6 µs | — | 2.2 ms | — | 11.33 | 0.12 ms | 73.8% |
| 322 | `MediaWiki\Title\TitleValue::assertValidSpec` | user | 1.1 | 3.1 µs | 6.1 µs | 101.4 µs | 68.7 µs | 6.17 | 0.12 ms | 73.9% |
| 323 | `WP_Theme_JSON::get_default_slugs` | user | 2.4 | 12.3 µs | 49.2 µs | 79.1 µs | 155.1 µs | 4.10 | 0.12 ms | 73.9% |
| 324 | `Wikimedia\Rdbms\Platform\SQLPlatform::tableNameWithAlias` | user | 27.4 | 24.6 µs | 49.2 µs | 190.5 µs | 315.2 µs | 11.33 | 0.12 ms | 74.0% |
| 325 | `Wikimedia\Rdbms\SelectQueryBuilder::where` | user | 26.8 | 1.5 µs | 3.1 µs | 33.4 µs | 76.6 µs | 2.55 | 0.12 ms | 74.0% |
| 326 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::consumeAttribs` | user | — | 6.1 µs | — | 59.8 µs | — | 32.00 | 0.12 ms | 74.1% |
| 327 | `get_network_option` | user | 9.3 | 12.3 µs | 49.2 µs | 595.1 µs | 1.4 ms | C ≈ 0 | 0.12 ms | 74.2% |
| 328 | `wp_is_stream` | user | 137.6 | 192 ns | 1.5 µs | 25.6 µs | 44.5 µs | C ≈ 0 | 0.12 ms | 74.2% |
| 329 | `MediaWiki\Parser\ParserOptions::setOptionLegacy` | user | — | 1.5 µs | — | 24.2 µs | — | C ≈ 0 | 0.12 ms | 74.3% |
| 330 | `Wikimedia\Rdbms\Platform\SQLPlatform::limitResult` | user | 25.6 | 1.5 µs | 3.1 µs | 42.6 µs | 59.6 µs | 3.73 | 0.12 ms | 74.3% |
| 331 | `filemtime` | built-in | 45.9 | 3.1 µs | 3.1 µs | 58.0 µs | 57.4 µs | 1.57 | 0.12 ms | 74.4% |
| 332 | `strrpos` | built-in | 19.0 | 96 ns | 192 ns | 11.9 µs | 25.2 µs | 16.00 | 0.12 ms | 74.4% |
| 333 | `untrailingslashit` | user | 165.7 | 192 ns | 1.5 µs | 37.3 µs | 56.2 µs | 31.00 | 0.12 ms | 74.5% |
| 334 | `LightnCandy\Runtime::sec` | user | — | 1.5 µs | — | 8.5 ms | — | 5.83 | 0.12 ms | 74.5% |
| 335 | `MediaWiki\Parser\Parser::handleInternalLinks2` | user | — | 24.6 µs | — | 1.2 ms | — | 6.80 | 0.12 ms | 74.6% |
| 336 | `MediaWiki\Parser\Parser::setFunctionHook` | user | — | 3.1 µs | — | 893.3 µs | — | 6.80 | 0.12 ms | 74.6% |
| 337 | `MediaWiki\Tidy\RemexCompatMunger::insertElement` | user | — | 6.1 µs | — | 39.8 µs | — | 2.93 | 0.12 ms | 74.7% |
| 338 | `WP_Block_Supports::apply_block_supports` | user | — | 49.2 µs | — | 294.1 µs | — | 8.25 | 0.12 ms | 74.7% |
| 339 | `Wikimedia\Rdbms\DBConnRef::selectField` | user | 25.3 | 393.2 µs | 786.4 µs | 2.5 ms | 2.9 ms | 10.67 | 0.12 ms | 74.8% |
| 340 | `Wikimedia\Rdbms\Database::completeCriticalSection` | user | 58.5 | 3.1 µs | 6.1 µs | 33.0 µs | 87.0 µs | 1.91 | 0.12 ms | 74.8% |
| 341 | `Wikimedia\Rdbms\Query::isWriteQuery` | user | 27.4 | 384 ns | 1.5 µs | 29.9 µs | 45.3 µs | 15.50 | 0.12 ms | 74.9% |
| 342 | `Wikimedia\Stats\Metrics\BaseMetric::setStatsdNamespaces` | user | 5.5 | 768 ns | 3.1 µs | 24.7 µs | 30.9 µs | 15.50 | 0.12 ms | 74.9% |
| 343 | `Wikimedia\Stats\Metrics\TimingMetric::observe` | user | 1.4 | 3.1 µs | 12.3 µs | 54.3 µs | 232.0 µs | 8.25 | 0.12 ms | 75.0% |
| 344 | `do_action` | user | 74.2 | 192 ns | 768 ns | 30.8 ms | 238.7 ms | 3.23 | 0.12 ms | 75.0% |
| 345 | `ksort` | built-in | 54.4 | 96 ns | 768 ns | 165.2 µs | 73.6 µs | 2.21 | 0.12 ms | 75.1% |
| 346 | `mysqli_real_connect` | built-in | 0.4 | 196.6 µs | 393.2 µs | 402.5 µs | 692.7 µs | 2.04 | 0.12 ms | 75.1% |
| 347 | `{closure:/home/buzz/phprust/target/timing-apps/wordpress/wp-includes/php-ai-client/autoload.php:14}` † | user | 4.7 | 3.1 µs | 24.6 µs | 65.9 µs | 239.5 µs | 13.98 | 0.12 ms | 75.2% |
| 348 | `MediaWiki\Message\Message::inLanguage` | user | 31.2 | 3.1 µs | 24.6 µs | 48.3 µs | 182.1 µs | 15.00 | 0.11 ms | 75.2% |
| 349 | `MediaWiki\Parser\Parser::clearState` | user | — | 24.6 µs | — | 137.9 µs | — | 6.60 | 0.11 ms | 75.3% |
| 350 | `StringUtils::explode` | user | — | 1.5 µs | — | 26.4 µs | — | 10.33 | 0.11 ms | 75.3% |
| 351 | `WP_Icons_Registry::register` | user | 31.7 | 1.5 µs | 12.3 µs | 54.8 µs | 86.0 µs | 15.00 | 0.11 ms | 75.4% |
| 352 | `WP_Theme_JSON::split_selector_list` | user | 38.8 | 1.5 µs | 12.3 µs | 39.2 µs | 61.8 µs | 2.65 | 0.11 ms | 75.4% |
| 353 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::makeValueOrSegmentList` | user | 48.3 | 768 ns | 3.1 µs | 34.9 µs | 56.6 µs | 5.67 | 0.11 ms | 75.5% |
| 354 | `Wikimedia\Parsoid\DOM\Document::__construct` | user | — | 12.3 µs | — | 156.6 µs | — | 29.00 | 0.11 ms | 75.5% |
| 355 | `Wikimedia\Stats\Metrics\BaseMetric::addLabel` | user | 10.5 | 3.1 µs | 12.3 µs | 46.9 µs | 101.8 µs | 10.33 | 0.11 ms | 75.6% |
| 356 | `call_user_func_array` | built-in | 16.6 | 768 ns | 3.1 µs | 529.4 µs | 1.9 ms | 4.50 | 0.11 ms | 75.6% |
| 357 | `get_template_directory_uri` | user | 54.4 | 12.3 µs | 98.3 µs | 129.7 µs | 318.9 µs | C ≈ 0 | 0.11 ms | 75.7% |
| 358 | `serialize` | built-in | 11.3 | 1.5 µs | 3.1 µs | 39.6 µs | 84.7 µs | 2.75 | 0.11 ms | 75.7% |
| 359 | `traverse_and_serialize_block` | user | 23.6 | 1.5 µs | 6.1 µs | 129.6 µs | 311.8 µs | 29.00 | 0.11 ms | 75.8% |
| 360 | `wp_print_font_faces_from_style_variations` | user | 0.3 | 12.6 ms | 100.7 ms | 18.7 ms | 166.3 ms | 2.87 | 0.11 ms | 75.8% |
| 361 | `MediaWiki\Linker\Linker::titleAttrib` | user | — | 393.2 µs | — | 5.0 ms | — | 7.75 | 0.11 ms | 75.9% |
| 362 | `MediaWiki\Tidy\RemexCompatFormatter::characters` | user | — | 3.1 µs | — | 71.7 µs | — | 6.40 | 0.11 ms | 75.9% |
| 363 | `Symfony\Component\Yaml\Inline::parseScalar` | user | — | 3.1 µs | — | 22.5 µs | — | 28.00 | 0.11 ms | 76.0% |
| 364 | `WP_Query::parse_query` | user | 1.2 | 49.2 µs | 196.6 µs | 178.5 µs | 384.6 µs | 6.40 | 0.11 ms | 76.0% |
| 365 | `WP_Scripts::localize` | user | 7.6 | 3.1 µs | 24.6 µs | 83.0 µs | 237.5 µs | 28.00 | 0.11 ms | 76.0% |
| 366 | `Wikimedia\Rdbms\JoinGroupBase::table` | user | 26.4 | 768 ns | 1.5 µs | 21.7 µs | 64.8 µs | 4.38 | 0.11 ms | 76.1% |
| 367 | `Wikimedia\Rdbms\SelectQueryBuilder::fetchField` | user | 25.3 | 393.2 µs | 786.4 µs | 2.6 ms | 2.9 ms | 14.50 | 0.11 ms | 76.1% |
| 368 | `Wikimedia\Stats\Metrics\CounterMetric::incrementBy` | user | 4.0 | 6.1 µs | 24.6 µs | 30.2 µs | 109.9 µs | C ≈ 0 | 0.11 ms | 76.2% |
| 369 | `array_filter` | built-in | 30.3 | 96 ns | 768 ns | 107.4 µs | 255.0 µs | 4.38 | 0.11 ms | 76.2% |
| 370 | `convert_smilies` | user | 1.3 | 6.1 µs | 49.2 µs | 313.7 µs | 90.9 µs | 28.00 | 0.11 ms | 76.3% |
| 371 | `map_meta_cap` | user | 57.2 | 768 ns | 6.1 µs | 448.9 µs | 1.1 ms | 7.75 | 0.11 ms | 76.3% |
| 372 | `sanitize_term` | user | 5.5 | 3.1 µs | 24.6 µs | 26.6 µs | 106.2 µs | 28.00 | 0.11 ms | 76.4% |
| 373 | `traverse_and_serialize_blocks` | user | 3.7 | 24.6 µs | 196.6 µs | 138.6 µs | 542.3 µs | 10.00 | 0.11 ms | 76.4% |
| 374 | `MediaWiki\Parser\Preprocessor_Hash::preprocessToObj` | user | — | 12.3 µs | — | 327.9 µs | — | C ≈ 0 | 0.10 ms | 76.5% |
| 375 | `MediaWiki\Title\Title::makeTitle` | user | 0.2 | 6.1 µs | 24.6 µs | 41.9 µs | 149.6 µs | 14.00 | 0.10 ms | 76.5% |
| 376 | `WP_Block_Type::__construct` | user | 41.8 | 3.1 µs | 24.6 µs | 66.4 µs | 113.4 µs | 14.00 | 0.10 ms | 76.6% |
| 377 | `WP_Comment_Query::get_comment_ids` | user | 1.3 | 196.6 µs | 393.2 µs | 1.0 ms | 921.7 µs | 27.00 | 0.10 ms | 76.6% |
| 378 | `WP_Hook::has_filter` | user | 43.7 | 768 ns | 3.1 µs | 41.2 µs | 183.7 µs | 9.67 | 0.10 ms | 76.6% |
| 379 | `WP_Theme_JSON_Resolver::get_theme_data` | user | 2.4 | 49.2 µs | 12.3 µs | 9.3 ms | 30.0 ms | 27.00 | 0.10 ms | 76.7% |
| 380 | `Wikimedia\ObjectCache\WANObjectCache::determineKeyGroupForStats` | user | 3.5 | 1.5 µs | 6.1 µs | 25.6 µs | 35.5 µs | 9.67 | 0.10 ms | 76.7% |
| 381 | `Wikimedia\Rdbms\SelectQueryBuilder::fields` | user | 26.7 | 768 ns | 1.5 µs | 32.6 µs | 41.5 µs | 9.67 | 0.10 ms | 76.8% |
| 382 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::interpretAttribMatches` | user | — | 3.1 µs | — | 52.0 µs | — | 7.50 | 0.10 ms | 76.8% |
| 383 | `wp_register_colors_support` | user | 41.8 | 384 ns | 1.5 µs | 28.7 µs | 31.6 µs | 4.25 | 0.10 ms | 76.9% |
| 384 | `{closure} InBody.php:63` | user | — | — | — | — | — | 27.00 | 0.10 ms | 76.9% |
| 385 | `DOMDocument::createElement` | built-in | — | 768 ns | — | 17.5 µs | — | 4.57 | 0.10 ms | 77.0% |
| 386 | `FilterIterator::next` | built-in | 22.7 | 768 ns | 12.3 µs | 57.0 µs | 99.7 µs | 4.57 | 0.10 ms | 77.0% |
| 387 | `LocalisationCache::initLanguage` | user | 0.1 | 3.1 ms | 12.6 ms | 5.8 ms | 19.5 ms | 2.92 | 0.10 ms | 77.1% |
| 388 | `MediaWiki\Parser\PPDStack_Hash::__construct` | user | — | 384 ns | — | 13.4 µs | — | 9.33 | 0.10 ms | 77.1% |
| 389 | `MediaWiki\Registration\ExtensionRegistry::exportExtractedData` | user | 0.1 | 98.3 µs | 196.6 µs | 171.7 µs | 444.9 µs | C ≈ 0 | 0.10 ms | 77.1% |
| 390 | `MediaWiki\Title\Title::isExternal` | user | 1.3 | 384 ns | 1.5 µs | 27.8 µs | 11.7 µs | 7.25 | 0.10 ms | 77.2% |
| 391 | `MessageCache::load` | user | 31.1 | 3.1 µs | 6.1 µs | 15.5 ms | 33.0 ms | 6.00 | 0.10 ms | 77.2% |
| 392 | `WP_Dependencies::enqueue` | user | 5.6 | 1.5 µs | 6.1 µs | 27.5 µs | 36.6 µs | 5.17 | 0.10 ms | 77.3% |
| 393 | `WP_HTML_Tag_Processor::get_tag` | user | 68.4 | 384 ns | 3.1 µs | 39.6 µs | 50.9 µs | 5.17 | 0.10 ms | 77.3% |
| 394 | `Wikimedia\Rdbms\Database::selectDomain` | user | 29.8 | 12.3 µs | 24.6 µs | 59.1 µs | 165.8 µs | 3.27 | 0.10 ms | 77.4% |
| 395 | `Wikimedia\RemexHtml\Serializer\Serializer::endDocument` | user | — | 1.5 µs | — | 33.1 µs | — | 7.25 | 0.10 ms | 77.4% |
| 396 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::__construct` | user | — | 1.5 µs | — | 23.4 µs | — | 4.57 | 0.10 ms | 77.4% |
| 397 | `content_url` | user | 59.1 | 1.5 µs | 12.3 µs | 57.6 µs | 100.4 µs | 13.50 | 0.10 ms | 77.5% |
| 398 | `get_post_type_capabilities` | user | 11.6 | 1.5 µs | 12.3 µs | 37.9 µs | 45.5 µs | 9.33 | 0.10 ms | 77.5% |
| 399 | `mb_check_encoding` | built-in | 154.9 | 96 ns | 384 ns | 28.1 µs | 66.1 µs | 2.79 | 0.10 ms | 77.6% |
| 400 | `MediaWiki\Message\Message::newFromSpecifier` | user | 31.1 | 3.1 µs | 6.1 µs | 47.5 µs | 146.8 µs | 7.00 | 0.10 ms | 77.6% |
| 401 | `MediaWiki\Title\Title::getLocalURL` | user | 0.1 | 24.6 µs | 98.3 µs | 181.6 µs | 324.7 µs | 5.00 | 0.10 ms | 77.7% |
| 402 | `MediaWiki\User\User::isItemLoaded` | user | 2.1 | 192 ns | 768 ns | 12.7 µs | 39.2 µs | 9.00 | 0.10 ms | 77.7% |
| 403 | `WP_Block_Type_Registry::register` | user | 41.8 | 3.1 µs | 24.6 µs | 67.7 µs | 144.6 µs | 7.00 | 0.10 ms | 77.7% |
| 404 | `WP_Duotone::migrate_experimental_duotone_support_flag` | user | 41.4 | 192 ns | 768 ns | 23.8 µs | 33.7 µs | 5.00 | 0.10 ms | 77.8% |
| 405 | `WP_HTML_Tag_Processor::skip_whitespace` | user | 184.2 | 96 ns | 768 ns | 25.8 µs | 35.3 µs | 7.00 | 0.10 ms | 77.8% |
| 406 | `WP_Query::generate_cache_key` | user | 1.2 | 49.2 µs | 196.6 µs | 141.5 µs | 460.8 µs | 25.00 | 0.10 ms | 77.9% |
| 407 | `Wikimedia\Rdbms\Database::selectSQLText` | user | 26.6 | 49.2 µs | 98.3 µs | 871.1 µs | 3.3 ms | 7.00 | 0.10 ms | 77.9% |
| 408 | `Wikimedia\Rdbms\DatabaseDomain::equals` | user | 60.7 | 384 ns | 1.5 µs | 25.0 µs | 61.1 µs | 7.00 | 0.10 ms | 77.9% |
| 409 | `Wikimedia\Rdbms\Platform\SQLPlatform::selectOptionsIncludeLocking` | user | 26.6 | 1.5 µs | 3.1 µs | 31.2 µs | 82.0 µs | 25.00 | 0.10 ms | 78.0% |
| 410 | `Wikimedia\RemexHtml\TreeBuilder\InBody::endDocument` | user | — | 12.3 µs | — | 49.8 µs | — | 25.00 | 0.10 ms | 78.0% |
| 411 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::popAllUpToName` | user | — | 12.3 µs | — | 150.8 µs | — | C ≈ 0 | 0.10 ms | 78.1% |
| 412 | `create_initial_post_types` | user | 0.7 | 393.2 µs | 3.1 ms | 954.6 µs | 6.7 ms | C ≈ 0 | 0.10 ms | 78.1% |
| 413 | `get_metadata_raw` | user | 24.1 | 3.1 µs | 24.6 µs | 774.8 µs | 1.2 ms | 5.80 | 0.10 ms | 78.2% |
| 414 | `get_theme_file_uri` | user | 54.4 | 24.6 µs | 98.3 µs | 185.7 µs | 631.3 µs | 9.00 | 0.10 ms | 78.2% |
| 415 | `ini_get_all` | built-in | 0.4 | 49.2 µs | 196.6 µs | 220.8 µs | 416.6 µs | 3.18 | 0.10 ms | 78.2% |
| 416 | `intval` | built-in | 53.9 | 48 ns | 384 ns | 19.1 µs | 28.6 µs | 3.67 | 0.10 ms | 78.3% |
| 417 | `parse_str` | built-in | 39.0 | 96 ns | 1.5 µs | 37.8 µs | 184.3 µs | 13.00 | 0.10 ms | 78.3% |
| 418 | `MediaWiki\Parser\PPFrame_Hash::__construct` | user | — | 12.3 µs | — | 638.7 µs | — | 24.00 | 0.09 ms | 78.4% |
| 419 | `MediaWiki\Parser\Parser::handleMagicLinks` | user | — | 6.1 µs | — | 47.8 µs | — | 24.00 | 0.09 ms | 78.4% |
| 420 | `MediaWiki\Parser\ParserOptions::getLazyOptions` | user | — | 96 ns | — | 22.5 µs | — | 12.50 | 0.09 ms | 78.4% |
| 421 | `MediaWiki\Parser\Sanitizer::escapeIdInternal` | user | — | 1.5 µs | — | 24.9 µs | — | C ≈ 0 | 0.09 ms | 78.5% |
| 422 | `MediaWiki\Tidy\RemexDriver::tidy` | user | — | 196.6 µs | — | 10.3 ms | — | 6.75 | 0.09 ms | 78.5% |
| 423 | `Wikimedia\Rdbms\DatabaseDomain::convertToString` | user | 1.1 | 1.5 µs | 12.3 µs | 18.3 µs | 101.3 µs | C ≈ 0 | 0.09 ms | 78.6% |
| 424 | `Wikimedia\Rdbms\DatabaseMySQL::selectSQLText` | user | 26.6 | 49.2 µs | 196.6 µs | 872.8 µs | 3.3 ms | 4.29 | 0.09 ms | 78.6% |
| 425 | `Wikimedia\Rdbms\LoadBalancer::getReaderIndex` | user | 29.3 | 1.5 µs | 6.1 µs | 27.6 µs | 66.5 µs | C ≈ 0 | 0.09 ms | 78.6% |
| 426 | `Wikimedia\Rdbms\LoadBalancer::runPrimaryTransactionIdleCallbacks` | user | 0.6 | 24.6 µs | 98.3 µs | 87.5 µs | 361.5 µs | 24.00 | 0.09 ms | 78.7% |
| 427 | `Wikimedia\RemexHtml\TreeBuilder\InBody::endTag` | user | — | 12.3 µs | — | 130.4 µs | — | 6.75 | 0.09 ms | 78.7% |
| 428 | `Wikimedia\Stats\StatsCache::get` | user | 5.5 | 1.5 µs | 6.1 µs | 24.6 µs | 33.0 µs | 4.83 | 0.09 ms | 78.8% |
| 429 | `array_replace_recursive` | built-in | 239.9 | 48 ns | 192 ns | 63.6 µs | 62.7 µs | 2.53 | 0.09 ms | 78.8% |
| 430 | `get_comment_delimited_block_content` | user | 31.5 | 768 ns | 6.1 µs | 36.1 µs | 69.2 µs | 24.00 | 0.09 ms | 78.8% |
| 431 | `get_theme_root_uri` | user | 54.5 | 6.1 µs | 49.2 µs | 120.9 µs | 296.2 µs | 8.67 | 0.09 ms | 78.9% |
| 432 | `wp_default_script_modules` | user | 0.4 | 393.2 µs | 3.1 ms | 635.7 µs | 4.9 ms | 6.75 | 0.09 ms | 78.9% |
| 433 | `wp_timezone_choice` | user | 0.0 | 3.1 ms | 12.6 ms | 3.5 ms | 17.8 ms | 12.50 | 0.09 ms | 79.0% |
| 434 | `{closure} Runtime.php:441` | user | — | — | — | — | — | 12.50 | 0.09 ms | 79.0% |
| 435 | `DOMDocument::__construct` | built-in | — | 1.5 µs | — | 20.9 µs | — | 8.33 | 0.09 ms | 79.0% |
| 436 | `LocalisationCache::mergeMagicWords` | user | — | 196.6 µs | — | 302.6 µs | — | 12.00 | 0.09 ms | 79.1% |
| 437 | `MapCacheLRU::getCurrentTime` | user | 27.1 | 768 ns | 1.5 µs | 34.7 µs | 46.1 µs | 3.75 | 0.09 ms | 79.1% |
| 438 | `MediaWiki\Context\RequestContext::msg` | user | — | 6.1 µs | — | 51.4 µs | — | 23.00 | 0.09 ms | 79.2% |
| 439 | `MediaWiki\Html\Html::rawElement` | user | — | 6.1 µs | — | 86.7 µs | — | 2.57 | 0.09 ms | 79.2% |
| 440 | `MediaWiki\Logger\LegacyLogger::__construct` | user | 3.9 | 1.5 µs | 6.1 µs | 25.0 µs | 48.5 µs | 12.00 | 0.09 ms | 79.2% |
| 441 | `MediaWiki\Parser\Parser::handleAllQuotes` | user | — | 6.1 µs | — | 38.7 µs | — | 12.00 | 0.09 ms | 79.3% |
| 442 | `MediaWiki\Tidy\RemexCompatMunger::characters` | user | — | 12.3 µs | — | 74.8 µs | — | 6.50 | 0.09 ms | 79.3% |
| 443 | `WP_Block_Type_Registry::is_registered` | user | 43.7 | 96 ns | 384 ns | 26.8 µs | 28.8 µs | 23.00 | 0.09 ms | 79.3% |
| 444 | `WP_Post::get_instance` | user | 31.9 | 1.5 µs | 12.3 µs | 411.4 µs | 962.3 µs | 5.40 | 0.09 ms | 79.4% |
| 445 | `Wikimedia\ObjectCache\BagOStuff::getWithSetCallback` | user | 43.6 | 24.6 µs | 49.2 µs | 28.7 ms | 78.3 ms | 3.44 | 0.09 ms | 79.4% |
| 446 | `Wikimedia\Rdbms\DatabaseDomain::isUnspecified` | user | 60.1 | 192 ns | 384 ns | 18.7 µs | 39.2 µs | 3.75 | 0.09 ms | 79.5% |
| 447 | `Wikimedia\Rdbms\LBFactory::commitPrimaryChanges` | user | 0.6 | 98.3 µs | 393.2 µs | 836.5 µs | 1.9 ms | 23.00 | 0.09 ms | 79.5% |
| 448 | `Wikimedia\Rdbms\Platform\SQLPlatform::fieldNamesWithAlias` | user | 1.2 | 6.1 µs | 12.3 µs | 57.1 µs | 140.5 µs | 4.67 | 0.09 ms | 79.5% |
| 449 | `Wikimedia\Rdbms\SelectQueryBuilder::__construct` | user | 26.6 | 384 ns | 768 ns | 31.2 µs | 34.3 µs | 4.14 | 0.09 ms | 79.6% |
| 450 | `Wikimedia\Rdbms\ServerInfo::getServerCount` | user | 29.3 | 384 ns | 768 ns | 21.9 µs | 38.8 µs | 12.00 | 0.09 ms | 79.6% |
| 451 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::handleAttribsAndClose` | user | — | 24.6 µs | — | 212.9 µs | — | 3.44 | 0.09 ms | 79.7% |
| 452 | `Wikimedia\Stats\StatsFactory::getMetric` | user | 5.5 | 6.1 µs | 24.6 µs | 78.1 µs | 584.0 µs | 6.50 | 0.09 ms | 79.7% |
| 453 | `_http_build_query` | user | 39.2 | 384 ns | 1.5 µs | 42.6 µs | 64.2 µs | 23.00 | 0.09 ms | 79.7% |
| 454 | `_register_theme_block_patterns` | user | 0.4 | 1.6 ms | 3.1 ms | 2.0 ms | 7.9 ms | C ≈ 0 | 0.09 ms | 79.8% |
| 455 | `is_readable` | built-in | 8.0 | 1.5 µs | 6.1 µs | 42.1 µs | 67.0 µs | 4.67 | 0.09 ms | 79.8% |
| 456 | `parse_url` | built-in | 44.5 | 384 ns | 1.5 µs | 48.2 µs | 43.3 µs | 2.22 | 0.09 ms | 79.8% |
| 457 | `(main)` | user | — | — | — | — | — | 8.00 | 0.08 ms | 79.9% |
| 458 | `MediaWiki\Skin\SkinComponentMenu::getTemplateData` | user | — | 1.6 ms | — | 16.2 ms | — | 8.00 | 0.08 ms | 79.9% |
| 459 | `MediaWiki\User\Options\UserOptionsManager::loadOriginalOptions` | user | 0.0 | 12.3 µs | 393.2 µs | 206.5 µs | 1.1 ms | 22.00 | 0.08 ms | 80.0% |
| 460 | `MessageCache::isLanguageLoaded` | user | 31.2 | 1.5 µs | 6.1 µs | 36.1 µs | 81.8 µs | 8.00 | 0.08 ms | 80.0% |
| 461 | `RegexIterator::accept` | built-in | 29.7 | 384 ns | 3.1 µs | 40.4 µs | 62.3 µs | 4.50 | 0.08 ms | 80.0% |
| 462 | `Symfony\Component\Yaml\Parser::isCurrentLineComment` | user | — | 192 ns | — | 11.7 µs | — | 22.00 | 0.08 ms | 80.1% |
| 463 | `WP_Block_Type_Registry::get_instance` | user | 65.2 | 48 ns | 384 ns | 32.0 µs | 27.0 µs | 2.62 | 0.08 ms | 80.1% |
| 464 | `WP_HTML_Tag_Processor::get_updated_html` | user | 24.8 | 12.3 µs | 98.3 µs | 1.9 ms | 7.4 ms | 11.50 | 0.08 ms | 80.1% |
| 465 | `WP_Styles::add_data` | user | 73.3 | 384 ns | 1.5 µs | 53.7 µs | 42.1 µs | C ≈ 0 | 0.08 ms | 80.2% |
| 466 | `WP_Theme_JSON::get_viewport_media_queries` | user | 19.0 | 768 ns | 3.1 µs | 26.6 µs | 61.6 µs | 4.00 | 0.08 ms | 80.2% |
| 467 | `WP_Widget::_register_one` | user | 7.9 | 3.1 µs | 24.6 µs | 43.8 µs | 139.1 µs | C ≈ 0 | 0.08 ms | 80.2% |
| 468 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::insertElement` | user | — | 6.1 µs | — | 74.1 µs | — | 11.50 | 0.08 ms | 80.3% |
| 469 | `_WP_Dependency::add_data` | user | 90.9 | 96 ns | 384 ns | 53.1 µs | 26.0 µs | 22.00 | 0.08 ms | 80.3% |
| 470 | `_wp_specialchars` | user | 144.6 | 192 ns | 1.5 µs | 85.7 µs | 247.5 µs | 5.20 | 0.08 ms | 80.4% |
| 471 | `array_search` | built-in | 535.7 | 48 ns | 192 ns | 26.6 µs | 252.3 µs | 2.62 | 0.08 ms | 80.4% |
| 472 | `get_raw_theme_root` | user | 185.5 | 48 ns | 384 ns | 147.6 µs | 30.4 µs | 22.00 | 0.08 ms | 80.4% |
| 473 | `hash` | built-in | 60.0 | 1.5 µs | 1.5 µs | 990.8 µs | 540.5 µs | 1.26 | 0.08 ms | 80.5% |
| 474 | `is_multisite` | user | 192.6 | 48 ns | 192 ns | 25.3 µs | 32.1 µs | 4.50 | 0.08 ms | 80.5% |
| 475 | `wp_has_border_feature_support` | user | 41.8 | 384 ns | 3.1 µs | 34.3 µs | 42.6 µs | 22.00 | 0.08 ms | 80.5% |
| 476 | `wp_should_skip_block_supports_serialization` | user | — | 192 ns | — | 36.3 µs | — | 8.00 | 0.08 ms | 80.6% |
| 477 | `{closure} Message.php:430` | user | — | — | — | — | — | 4.50 | 0.08 ms | 80.6% |
| 478 | `MediaWiki\Config\ServiceOptions::__construct` | user | 4.0 | 3.1 µs | 12.3 µs | 131.4 µs | 220.7 µs | 2.33 | 0.08 ms | 80.7% |
| 479 | `MediaWiki\Language\Language::getMagic` | user | — | 768 ns | — | 843.9 µs | — | 11.00 | 0.08 ms | 80.7% |
| 480 | `MediaWiki\MediaWikiServices::getMessageCache` | user | 32.0 | 768 ns | 1.5 µs | 1.1 ms | 4.5 ms | 4.33 | 0.08 ms | 80.7% |
| 481 | `MediaWiki\Title\MediaWikiTitleCodec::getNamespaceName` | user | 0.4 | 3.1 µs | 24.6 µs | 4.7 ms | 2.5 ms | 4.33 | 0.08 ms | 80.8% |
| 482 | `MediaWiki\Title\MediaWikiTitleCodec::getPrefixedDBkey` | user | 0.6 | 6.1 µs | 12.3 µs | 169.7 µs | 88.0 µs | 11.00 | 0.08 ms | 80.8% |
| 483 | `WP_List_Util::pluck` | user | 12.4 | 96 ns | 1.5 µs | 31.8 µs | 69.7 µs | 3.86 | 0.08 ms | 80.8% |
| 484 | `WP_REST_Request::get_parameter_order` | user | 29.1 | 1.5 µs | 12.3 µs | 37.9 µs | 145.2 µs | C ≈ 0 | 0.08 ms | 80.9% |
| 485 | `WP_User::get_role_caps` | user | 7.2 | 3.1 µs | 12.3 µs | 43.1 µs | 108.9 µs | C ≈ 0 | 0.08 ms | 80.9% |
| 486 | `Wikimedia\ObjectFactory\ObjectFactory::getObjectFromSpec` | user | 1.2 | 12.3 µs | 98.3 µs | 3.2 ms | 9.9 ms | 2.54 | 0.08 ms | 80.9% |
| 487 | `Wikimedia\Rdbms\Database::assertQueryIsCurrentlyAllowed` | user | 27.2 | 1.5 µs | 6.1 µs | 33.0 µs | 66.3 µs | 4.33 | 0.08 ms | 81.0% |
| 488 | `Wikimedia\Rdbms\DatabaseFactory::attributesFromType` | user | 1.6 | 3.1 µs | 12.3 µs | 44.2 µs | 1.9 ms | 21.00 | 0.08 ms | 81.0% |
| 489 | `Wikimedia\Rdbms\TransactionProfiler::pingAndCheckThreshold` | user | 27.7 | 768 ns | 768 ns | 20.3 µs | 29.6 µs | 3.86 | 0.08 ms | 81.0% |
| 490 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::startTag` | user | — | 12.3 µs | — | 266.0 µs | — | 3.22 | 0.08 ms | 81.1% |
| 491 | `Wikimedia\RemexHtml\TreeBuilder\InBody::startTag` | user | — | 12.3 µs | — | 76.0 µs | — | 3.50 | 0.08 ms | 81.1% |
| 492 | `Wikimedia\RequestTimeout\Detail\BasicRequestTimeout::enterCriticalSection` | user | 58.2 | 192 ns | 384 ns | 24.3 µs | 75.5 µs | 7.67 | 0.08 ms | 81.1% |
| 493 | `Wikimedia\Stats\Metrics\BaseMetric::addLabelKey` | user | 10.5 | 384 ns | 1.5 µs | 30.4 µs | 29.5 µs | 3.86 | 0.08 ms | 81.2% |
| 494 | `_wp_get_current_user` | user | 81.3 | 96 ns | 768 ns | 1.5 ms | 5.1 ms | 7.67 | 0.08 ms | 81.2% |
| 495 | `compact` | built-in | 16.9 | 768 ns | 3.1 µs | 38.4 µs | 63.0 µs | 3.00 | 0.08 ms | 81.2% |
| 496 | `has_filter` | user | 58.9 | 768 ns | 6.1 µs | 43.0 µs | 255.6 µs | 2.67 | 0.08 ms | 81.3% |
| 497 | `register_taxonomy` | user | 5.8 | 12.3 µs | 98.3 µs | 219.8 µs | 1.0 ms | C ≈ 0 | 0.08 ms | 81.3% |
| 498 | `str_ireplace` | built-in | 0.7 | 1.5 µs | 3.1 µs | 27.1 µs | 27.0 µs | 2.82 | 0.08 ms | 81.3% |
| 499 | `user_can` | user | 56.8 | 6.1 µs | 49.2 µs | 474.0 µs | 1.3 ms | 3.86 | 0.08 ms | 81.4% |
| 500 | `utf8_uri_encode` | user | 8.7 | 3.1 µs | 12.3 µs | 45.8 µs | 158.8 µs | 6.00 | 0.08 ms | 81.4% |
| 501 | `wp_get_theme` | user | 16.7 | 12.3 µs | 98.3 µs | 261.3 µs | 739.4 µs | 7.67 | 0.08 ms | 81.5% |
| 502 | `wp_parse_str` | user | 38.5 | 384 ns | 3.1 µs | 40.2 µs | 188.7 µs | 21.00 | 0.08 ms | 81.5% |
| 503 | `wp_register_typography_support` | user | 41.8 | 384 ns | 1.5 µs | 36.4 µs | 48.3 µs | 7.67 | 0.08 ms | 81.5% |
| 504 | `wp_styles` | user | 88.4 | 48 ns | 384 ns | 432.9 µs | 2.3 ms | 5.00 | 0.08 ms | 81.6% |
| 505 | `wpdb::_real_escape` | user | 16.3 | 3.1 µs | 12.3 µs | 96.4 µs | 609.7 µs | 21.00 | 0.08 ms | 81.6% |
| 506 | `MediaWiki\Language\Language::isMultibyte` | user | 15.0 | 384 ns | 1.5 µs | 23.0 µs | 33.1 µs | 20.00 | 0.08 ms | 81.6% |
| 507 | `MediaWiki\Languages\LanguageFactory::getLanguage` | user | 31.0 | 6.1 µs | 12.3 µs | 289.7 µs | 1.7 ms | 10.50 | 0.08 ms | 81.7% |
| 508 | `MediaWiki\Parser\Parser::braceSubstitution` | user | — | 49.2 µs | — | 7.9 ms | — | 5.75 | 0.08 ms | 81.7% |
| 509 | `MediaWiki\ResourceLoader\FileModule::getDefinitionSummary` | user | 8.8 | 98.3 µs | 196.6 µs | 6.2 ms | 14.2 ms | 7.33 | 0.08 ms | 81.7% |
| 510 | `MediaWiki\ResourceLoader\Module::setDependencyAccessCallbacks` | user | 10.3 | 768 ns | 1.5 µs | 4.1 µs | 32.0 µs | 20.00 | 0.08 ms | 81.8% |
| 511 | `MediaWiki\Utils\UrlUtils::parse` | user | 0.4 | 3.1 µs | 12.3 µs | 22.8 µs | 58.2 µs | 20.00 | 0.08 ms | 81.8% |
| 512 | `SqlBagOStuff::makeKeyInternal` | user | 10.7 | 1.5 µs | 6.1 µs | 55.9 µs | 56.8 µs | 20.00 | 0.08 ms | 81.8% |
| 513 | `WP_Block::refresh_context_dependents` | user | — | 3.1 µs | — | 61.6 µs | — | 4.17 | 0.08 ms | 81.9% |
| 514 | `WP_Script_Modules::register` | user | 10.8 | 768 ns | 3.1 µs | 39.1 µs | 63.5 µs | C ≈ 0 | 0.08 ms | 81.9% |
| 515 | `WP_Styles::do_item` | user | 8.0 | 3.1 µs | 12.3 µs | 266.0 µs | 715.1 µs | 10.50 | 0.08 ms | 81.9% |
| 516 | `Wikimedia\ObjectCache\BagOStuff::makeKey` | user | 17.6 | 3.1 µs | 6.1 µs | 203.4 µs | 84.7 µs | 4.17 | 0.08 ms | 82.0% |
| 517 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::set` | user | 44.5 | 1.5 µs | 6.1 µs | 10.7 ms | 5.9 ms | 7.33 | 0.08 ms | 82.0% |
| 518 | `Wikimedia\Rdbms\Database::getBindingHandle` | user | 90.6 | 96 ns | 384 ns | 20.8 µs | 25.6 µs | 3.71 | 0.08 ms | 82.0% |
| 519 | `Wikimedia\Rdbms\Database::trxLevel` | user | 34.5 | 384 ns | 1.5 µs | 28.5 µs | 29.5 µs | 10.50 | 0.08 ms | 82.1% |
| 520 | `Wikimedia\Rdbms\TransactionProfiler::recordQueryCompletion` | user | 27.4 | 3.1 µs | 12.3 µs | 27.3 µs | 87.2 µs | 1.76 | 0.08 ms | 82.1% |
| 521 | `get_file_data` | user | 8.8 | 12.3 µs | 24.6 µs | 179.5 µs | 311.4 µs | 10.50 | 0.08 ms | 82.1% |
| 522 | `sanitize_key` | user | 27.9 | 768 ns | 6.1 µs | 28.5 µs | 69.3 µs | 20.00 | 0.08 ms | 82.2% |
| 523 | `wp_allowed_protocols` | user | 59.0 | 384 ns | 1.5 µs | 36.7 µs | 46.1 µs | 4.17 | 0.08 ms | 82.2% |
| 524 | `wp_default_styles` | user | 0.4 | 196.6 µs | 786.4 µs | 405.4 µs | 2.1 ms | 10.50 | 0.08 ms | 82.2% |
| 525 | `wp_filter_object_list` | user | 13.2 | 3.1 µs | 12.3 µs | 127.3 µs | 170.4 µs | 10.50 | 0.08 ms | 82.3% |
| 526 | `wp_register_sidebar_widget` | user | 7.9 | 1.5 µs | 12.3 µs | 34.4 µs | 77.4 µs | C ≈ 0 | 0.08 ms | 82.3% |
| 527 | `wpdb::placeholder_escape` | user | 41.7 | 1.5 µs | 6.1 µs | 58.8 µs | 427.7 µs | 3.38 | 0.08 ms | 82.3% |
| 528 | `{closure} JavaScriptMinifier.php:1736` | user | — | — | — | — | — | C ≈ 0 | 0.08 ms | 82.4% |
| 529 | `LocalisationCache::getItem` | user | 2.2 | 384 ns | 768 ns | 6.3 ms | 19.6 ms | 2.38 | 0.07 ms | 82.4% |
| 530 | `MediaWiki\Cache\LinkCache::getSelectFields` | user | 0.4 | 6.1 µs | 12.3 µs | 90.1 µs | 370.8 µs | C ≈ 0 | 0.07 ms | 82.4% |
| 531 | `MediaWiki\HookContainer\HookRunner::__construct` | user | 5.1 | 192 ns | 384 ns | 14.3 µs | 27.2 µs | 3.25 | 0.07 ms | 82.4% |
| 532 | `MediaWiki\OutputTransform\Stages\HandleSectionLinks::replaceHeadings` | user | — | 12.3 µs | — | 8.8 ms | — | 10.00 | 0.07 ms | 82.5% |
| 533 | `MediaWiki\Parser\CacheTime::recordOption` | user | — | 96 ns | — | 30.2 µs | — | 1.82 | 0.07 ms | 82.5% |
| 534 | `MediaWiki\Settings\DynamicDefaultValues::computeDefaultFor` | user | 7.1 | 192 ns | 768 ns | 163.8 µs | 973.8 µs | 7.00 | 0.07 ms | 82.5% |
| 535 | `MediaWiki\Tidy\RemexCompatFormatter@anonymous /home/buzz/phprust/target/timing-apps/mediawiki/includes/Html/HtmlHelper.php:46$7::element` | user | — | — | — | — | — | C ≈ 0 | 0.07 ms | 82.6% |
| 536 | `WP_Block_Metadata_Registry::find_collection_path` | user | 41.4 | 384 ns | 1.5 µs | 27.8 µs | 68.1 µs | 4.60 | 0.07 ms | 82.6% |
| 537 | `WP_Block_Parser::parse` | user | 7.1 | 12.3 µs | 49.2 µs | 288.7 µs | 770.8 µs | 7.00 | 0.07 ms | 82.6% |
| 538 | `WP_Theme_JSON::get_block_selectors` | user | 27.8 | 3.1 µs | 24.6 µs | 56.4 µs | 133.4 µs | 3.00 | 0.07 ms | 82.7% |
| 539 | `Wikimedia\ObjectCache\WANObjectCache::getWithSetCallback` | user | 0.7 | 786.4 µs | 786.4 µs | 4.5 ms | 10.2 ms | 2.20 | 0.07 ms | 82.7% |
| 540 | `Wikimedia\Parsoid\Utils\DOMCompat::newDocument` | user | — | 12.3 µs | — | 193.4 µs | — | C ≈ 0 | 0.07 ms | 82.7% |
| 541 | `Wikimedia\Rdbms\LoadBalancer::getOpenPrimaryConnections` | user | 16.0 | 96 ns | 384 ns | 22.1 µs | 30.2 µs | 7.00 | 0.07 ms | 82.8% |
| 542 | `Wikimedia\Rdbms\QueryStatus::__construct` | user | 27.4 | 1.5 µs | 6.1 µs | 31.6 µs | 72.3 µs | 1.60 | 0.07 ms | 82.8% |
| 543 | `Wikimedia\Rdbms\TransactionManager::assertTransactionStatus` | user | 27.2 | 384 ns | 768 ns | 24.5 µs | 36.3 µs | 5.50 | 0.07 ms | 82.8% |
| 544 | `Wikimedia\Rdbms\TransactionProfiler::getCurrentTime` | user | 27.4 | 384 ns | 1.5 µs | 22.0 µs | 33.7 µs | 7.00 | 0.07 ms | 82.9% |
| 545 | `_wp_register_default_icons` | user | 0.4 | 393.2 µs | 1.6 ms | 502.1 µs | 3.6 ms | 4.60 | 0.07 ms | 82.9% |
| 546 | `absint` | user | 79.7 | 192 ns | 1.5 µs | 30.8 µs | 39.3 µs | 7.00 | 0.07 ms | 82.9% |
| 547 | `esc_attr` | user | 84.2 | 768 ns | 6.1 µs | 87.6 µs | 321.8 µs | 3.57 | 0.07 ms | 82.9% |
| 548 | `get_stylesheet` | user | 83.7 | 3.1 µs | 24.6 µs | 65.1 µs | 273.8 µs | 7.00 | 0.07 ms | 83.0% |
| 549 | `gzdeflate` | built-in | 0.1 | 24.6 µs | 98.3 µs | 49.8 µs | 246.9 µs | 4.00 | 0.07 ms | 83.0% |
| 550 | `wp_get_script_tag` | user | 16.7 | 49.2 µs | 196.6 µs | 199.5 µs | 1.5 ms | 4.60 | 0.07 ms | 83.0% |
| 551 | `wp_list_pluck` | user | 5.9 | 384 ns | 6.1 µs | 36.2 µs | 46.5 µs | 10.00 | 0.07 ms | 83.1% |
| 552 | `wp_maybe_grant_site_health_caps` | user | 56.8 | 384 ns | 1.5 µs | 37.5 µs | 189.8 µs | 10.00 | 0.07 ms | 83.1% |
| 553 | `{closure} CriticalSectionScope.php:57` | user | — | — | — | — | — | 1.90 | 0.07 ms | 83.1% |
| 554 | `MediaWiki\Api\ApiResult::applyTransformations` | user | 0.7 | 6.1 µs | 24.6 µs | 2.3 ms | 681.7 µs | 18.00 | 0.07 ms | 83.2% |
| 555 | `MediaWiki\Language\Language::getNamespaces` | user | 0.6 | 192 ns | 768 ns | 3.9 ms | 20.0 ms | 5.25 | 0.07 ms | 83.2% |
| 556 | `MediaWiki\Message\Message::parseText` | user | — | 786.4 µs | — | 5.6 ms | — | C ≈ 0 | 0.07 ms | 83.2% |
| 557 | `MediaWiki\Parser\MagicWord::__construct` | user | — | 192 ns | — | 10.3 µs | — | 18.00 | 0.07 ms | 83.3% |
| 558 | `MediaWiki\Parser\MagicWordArray::matchAndRemove` | user | — | 6.1 µs | — | 136.8 µs | — | 6.67 | 0.07 ms | 83.3% |
| 559 | `MediaWiki\Parser\Sanitizer::escapeCombiningChar` | user | — | 384 ns | — | 24.8 µs | — | C ≈ 0 | 0.07 ms | 83.3% |
| 560 | `MediaWiki\Title\Title::newFromTextThrow` | user | 0.6 | 6.1 µs | 98.3 µs | 661.1 µs | 1.2 ms | C ≈ 0 | 0.07 ms | 83.3% |
| 561 | `WP_Font_Face_Resolver::to_theme_file_uri` | user | 54.3 | 24.6 µs | 196.6 µs | 189.9 µs | 635.7 µs | 6.67 | 0.07 ms | 83.4% |
| 562 | `WP_Theme_JSON::get_styles_for_block` | user | 2.8 | 49.2 µs | 393.2 µs | 432.1 µs | 1.4 ms | 9.50 | 0.07 ms | 83.4% |
| 563 | `Wikimedia\Rdbms\Platform\SQLPlatform::relationSchemaQualifier` | user | 54.6 | 384 ns | 768 ns | 19.1 µs | 45.8 µs | 6.67 | 0.07 ms | 83.4% |
| 564 | `Wikimedia\Rdbms\SelectQueryBuilder::caller` | user | 26.6 | 192 ns | 384 ns | 28.1 µs | 26.1 µs | 6.67 | 0.07 ms | 83.5% |
| 565 | `Wikimedia\Rdbms\TransactionManager::assertSessionStatus` | user | 27.2 | 192 ns | 768 ns | 28.9 µs | 35.3 µs | 5.25 | 0.07 ms | 83.5% |
| 566 | `Wikimedia\Rdbms\TransactionManager::explicitTrxActive` | user | 28.4 | 768 ns | 1.5 µs | 27.4 µs | 48.5 µs | 5.25 | 0.07 ms | 83.5% |
| 567 | `Wikimedia\RequestTimeout\CriticalSectionScope::__destruct` | user | 58.2 | 96 ns | 768 ns | 18.9 µs | 32.7 µs | 3.12 | 0.07 ms | 83.5% |
| 568 | `current_user_can` | user | 56.8 | 6.1 µs | 49.2 µs | 475.4 µs | 1.3 ms | 5.25 | 0.07 ms | 83.6% |
| 569 | `end` | built-in | 183.6 | 48 ns | 192 ns | 25.6 µs | 48.8 µs | 3.83 | 0.07 ms | 83.6% |
| 570 | `get_block_wrapper_attributes` | user | — | 49.2 µs | — | 311.7 µs | — | 4.40 | 0.07 ms | 83.6% |
| 571 | `get_site_url` | user | 32.6 | 6.1 µs | 49.2 µs | 168.7 µs | 395.5 µs | 6.67 | 0.07 ms | 83.7% |
| 572 | `is_callable` | built-in | 79.9 | 96 ns | 384 ns | 41.3 µs | 271.0 µs | 2.42 | 0.07 ms | 83.7% |
| 573 | `md5` | built-in | 38.5 | 384 ns | 1.5 µs | 303.1 µs | 257.5 µs | 1.50 | 0.07 ms | 83.7% |
| 574 | `wfMessage` | user | 31.1 | 3.1 µs | 12.3 µs | 47.8 µs | 157.9 µs | 2.31 | 0.07 ms | 83.8% |
| 575 | `wpdb::remove_placeholder_escape` | user | 13.7 | 1.5 µs | 12.3 µs | 34.8 µs | 72.9 µs | 5.25 | 0.07 ms | 83.8% |
| 576 | `ArrayIterator::current` | built-in | — | 192 ns | — | 808 ns | — | 9.00 | 0.06 ms | 83.8% |
| 577 | `MapCacheLRU::set` | user | 1.1 | 3.1 µs | 6.1 µs | 27.5 µs | 99.3 µs | 17.00 | 0.06 ms | 83.8% |
| 578 | `MediaWiki\Context\ContextSource::getContext` | user | 11.7 | 96 ns | 192 ns | 22.3 µs | 16.8 µs | 2.78 | 0.06 ms | 83.9% |
| 579 | `MediaWiki\Context\DerivativeContext::msg` | user | — | 6.1 µs | — | 38.7 µs | — | 17.00 | 0.06 ms | 83.9% |
| 580 | `MediaWiki\Linker\Linker::accesskey` | user | — | 384 ns | — | 2.4 ms | — | 9.00 | 0.06 ms | 83.9% |
| 581 | `MediaWiki\Parser\PPDStack_Hash::push` | user | — | 6.1 µs | — | 34.8 µs | — | 17.00 | 0.06 ms | 84.0% |
| 582 | `MediaWiki\Parser\Parser::handleInternalLinks` | user | — | 24.6 µs | — | 1.3 ms | — | 17.00 | 0.06 ms | 84.0% |
| 583 | `MediaWiki\Parser\Parser::replaceTableOfContentsMarker` | user | — | 196.6 µs | — | 51.5 ms | — | 17.00 | 0.06 ms | 84.0% |
| 584 | `MediaWiki\ResourceLoader\FileModule::__construct` | user | 8.8 | 6.1 µs | 24.6 µs | 116.3 µs | 665.4 µs | 9.00 | 0.06 ms | 84.0% |
| 585 | `MediaWiki\ResourceLoader\FileModule::getScriptFiles` | user | 17.5 | 3.1 µs | 12.3 µs | 715.3 µs | 1.2 ms | 9.00 | 0.06 ms | 84.1% |
| 586 | `MediaWiki\ResourceLoader\StartUpModule::getModuleRegistrations` | user | 0.0 | 402.7 ms | 805.3 ms | 465.2 ms | 1.34 s | 9.00 | 0.06 ms | 84.1% |
| 587 | `MediaWiki\Title\Title::secureAndSplit` | user | 0.3 | 49.2 µs | 98.3 µs | 635.7 µs | 908.2 µs | C ≈ 0 | 0.06 ms | 84.1% |
| 588 | `MessageCache::transform` | user | 0.7 | 768 ns | 1.5 µs | 10.4 ms | 21.6 µs | 6.33 | 0.06 ms | 84.1% |
| 589 | `WP_Block::__get` | user | — | 6.1 µs | — | 54.4 µs | — | 9.00 | 0.06 ms | 84.2% |
| 590 | `WP_Dependencies::add_data` | user | 90.9 | 192 ns | 1.5 µs | 53.5 µs | 31.9 µs | 6.33 | 0.06 ms | 84.2% |
| 591 | `WP_Hook::remove_filter` | user | 15.1 | 768 ns | 3.1 µs | 26.0 µs | 49.0 µs | 5.00 | 0.06 ms | 84.2% |
| 592 | `WP_Meta_Query::parse_query_vars` | user | 6.5 | 768 ns | 3.1 µs | 39.7 µs | 38.5 µs | 9.00 | 0.06 ms | 84.3% |
| 593 | `Wikimedia\ObjectCache\BagOStuff::makeGlobalKey` | user | 44.8 | 3.1 µs | 6.1 µs | 28.7 µs | 82.0 µs | 17.00 | 0.06 ms | 84.3% |
| 594 | `Wikimedia\RequestTimeout\CriticalSectionScope::__construct` | user | 58.2 | 192 ns | 384 ns | 21.8 µs | 42.0 µs | 9.00 | 0.06 ms | 84.3% |
| 595 | `class_alias` | built-in | 12.2 | 768 ns | 768 ns | 27.2 µs | 20.3 µs | 2.00 | 0.06 ms | 84.3% |
| 596 | `get_default_block_template_types` | user | 2.8 | 49.2 µs | 393.2 µs | 151.8 µs | 995.6 µs | C ≈ 0 | 0.06 ms | 84.4% |
| 597 | `get_template` | user | 112.1 | 3.1 µs | 24.6 µs | 58.6 µs | 378.6 µs | C ≈ 0 | 0.06 ms | 84.4% |
| 598 | `wp_enqueue_command_palette_assets` | user | 0.2 | 786.4 µs | 6.3 ms | 1.1 ms | 8.7 ms | C ≈ 0 | 0.06 ms | 84.4% |
| 599 | `wp_kses_bad_protocol` | user | 54.0 | 1.5 µs | 6.1 µs | 37.4 µs | 149.9 µs | 6.33 | 0.06 ms | 84.5% |
| 600 | `{closure} TemplateParser.php:297` | user | — | — | — | — | — | 17.00 | 0.06 ms | 84.5% |
| 601 | `Composer\Autoload\ClassLoader::findFile` | user | 4.9 | 384 ns | 768 ns | 22.3 µs | 43.7 µs | C ≈ 0 | 0.06 ms | 84.5% |
| 602 | `DateTimeZone::__construct` | built-in | 14.8 | 384 ns | 768 ns | 125.9 µs | 30.3 µs | 1.75 | 0.06 ms | 84.5% |
| 603 | `LightnCandy\Runtime::p` | user | — | 24.6 µs | — | 9.5 ms | — | 16.00 | 0.06 ms | 84.6% |
| 604 | `MapCacheLRU::getField` | user | 31.1 | 1.5 µs | 3.1 µs | 31.7 µs | 67.4 µs | 3.14 | 0.06 ms | 84.6% |
| 605 | `MediaWiki\Languages\LanguageConverterFactory::getLanguageConverter` | user | 0.4 | 1.5 µs | 6.1 µs | 65.6 µs | 375.4 µs | 6.00 | 0.06 ms | 84.6% |
| 606 | `MediaWiki\Message\Message::extractParam` | user | — | 384 ns | — | 726.3 µs | — | 4.75 | 0.06 ms | 84.6% |
| 607 | `MediaWiki\Parser\ParserOptions::lazyLoadOption` | user | — | 384 ns | — | 542.4 µs | — | 6.00 | 0.06 ms | 84.7% |
| 608 | `MediaWiki\Skin\SkinComponentListItem::makeListItem` | user | — | 196.6 µs | — | 5.1 ms | — | 2.88 | 0.06 ms | 84.7% |
| 609 | `MediaWiki\Title\MediaWikiTitleCodec::formatTitle` | user | 1.0 | 6.1 µs | 3.1 µs | 555.7 µs | 2.5 ms | 3.14 | 0.06 ms | 84.7% |
| 610 | `MediaWiki\Title\Title::isValid` | user | 0.5 | 192 ns | 384 ns | 220.2 µs | 477.2 µs | 16.00 | 0.06 ms | 84.7% |
| 611 | `MediaWiki\Title\Title::prefix` | user | 0.1 | 3.1 µs | 6.1 µs | 751.5 µs | 110.4 µs | 3.50 | 0.06 ms | 84.8% |
| 612 | `MediaWiki\User\User::getId` | user | 1.5 | 768 ns | 6.1 µs | 153.5 µs | 547.2 µs | C ≈ 0 | 0.06 ms | 84.8% |
| 613 | `SqlBagOStuff::fetchBlobs` | user | 0.3 | 786.4 µs | 1.6 ms | 3.3 ms | 11.7 ms | 3.14 | 0.06 ms | 84.8% |
| 614 | `WP_Admin_Bar::_bind` | user | 0.2 | 24.6 µs | 196.6 µs | 111.3 µs | 395.4 µs | 16.00 | 0.06 ms | 84.8% |
| 615 | `WP_Admin_Bar::_render_item` | user | 5.0 | 6.1 µs | 49.2 µs | 181.5 µs | 768.8 µs | 3.14 | 0.06 ms | 84.9% |
| 616 | `WP_Block_Parser::add_block_from_stack` | user | 4.0 | 768 ns | 12.3 µs | 35.2 µs | 60.3 µs | 6.00 | 0.06 ms | 84.9% |
| 617 | `WP_REST_Server::get_data_for_route` | user | 5.6 | 12.3 µs | 49.2 µs | 241.0 µs | 1.1 ms | 6.00 | 0.06 ms | 84.9% |
| 618 | `WP_Widget::__construct` | user | 6.5 | 1.5 µs | 12.3 µs | 32.5 µs | 57.4 µs | C ≈ 0 | 0.06 ms | 85.0% |
| 619 | `Wikimedia\Rdbms\CriticalSessionInfo::__construct` | user | 27.4 | 384 ns | 768 ns | 20.1 µs | 27.5 µs | 8.50 | 0.06 ms | 85.0% |
| 620 | `Wikimedia\Rdbms\Database::isOpen` | user | 58.4 | 192 ns | 384 ns | 24.4 µs | 34.5 µs | 8.50 | 0.06 ms | 85.0% |
| 621 | `Wikimedia\Rdbms\LoadBalancer::resolveGroups` | user | 30.0 | 384 ns | 384 ns | 13.5 µs | 59.2 µs | 3.50 | 0.06 ms | 85.0% |
| 622 | `Wikimedia\RemexHtml\DOM\DOMBuilder::insertNode` | user | — | 768 ns | — | 41.0 µs | — | 6.00 | 0.06 ms | 85.1% |
| 623 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::generateImpliedEndTagsAndPop` | user | — | 12.3 µs | — | 127.8 µs | — | 16.00 | 0.06 ms | 85.1% |
| 624 | `Wikimedia\Stats\Metrics\TimingMetric::fresh` | user | 1.4 | 768 ns | 1.5 µs | 21.2 µs | 32.2 µs | 16.00 | 0.06 ms | 85.1% |
| 625 | `Wikimedia\Timestamp\ConvertibleTimestamp::convert` | user | 0.5 | 24.6 µs | 49.2 µs | 74.3 µs | 260.8 µs | 8.50 | 0.06 ms | 85.1% |
| 626 | `_deep_replace` | user | 54.1 | 384 ns | 3.1 µs | 31.6 µs | 40.3 µs | 6.00 | 0.06 ms | 85.2% |
| 627 | `add_action` | user | 209.9 | 768 ns | 6.1 µs | 40.5 µs | 474.8 µs | 4.00 | 0.06 ms | 85.2% |
| 628 | `iterator_to_array` | built-in | 0.8 | 98.3 µs | 786.4 µs | 823.6 µs | 1.2 ms | C ≈ 0 | 0.06 ms | 85.2% |
| 629 | `register_theme_feature` | user | 8.6 | 3.1 µs | 12.3 µs | 39.6 µs | 133.0 µs | 4.75 | 0.06 ms | 85.2% |
| 630 | `sort` | built-in | 23.2 | 384 ns | 768 ns | 40.0 µs | 42.6 µs | 2.15 | 0.06 ms | 85.3% |
| 631 | `substr_count` | built-in | 0.7 | 192 ns | 768 ns | 9.5 µs | 15.9 µs | 8.50 | 0.06 ms | 85.3% |
| 632 | `wp_maybe_inline_styles` | user | — | 196.6 µs | — | 843.9 µs | — | C ≈ 0 | 0.06 ms | 85.3% |
| 633 | `wp_style_is` | user | 83.5 | 768 ns | 6.1 µs | 379.2 µs | 1.9 ms | 16.00 | 0.06 ms | 85.3% |
| 634 | `ArrayIterator::rewind` | built-in | — | 384 ns | — | 590 ns | — | 15.00 | 0.06 ms | 85.4% |
| 635 | `MediaWiki\Cache\LinkCache::getGoodLinkRowInternal` | user | 0.2 | 393.2 µs | 786.4 µs | 1.4 ms | 3.1 ms | 5.67 | 0.06 ms | 85.4% |
| 636 | `MediaWiki\Output\OutputPage::getJSVars` | user | — | 1.6 ms | — | 8.2 ms | — | C ≈ 0 | 0.06 ms | 85.4% |
| 637 | `MediaWiki\Parser\PPNode_Hash_Tree::__construct` | user | — | 384 ns | — | 24.4 µs | — | 4.50 | 0.06 ms | 85.4% |
| 638 | `MediaWiki\Parser\Sanitizer::armorFrenchSpaces` | user | — | 3.1 µs | — | 45.1 µs | — | 3.80 | 0.06 ms | 85.5% |
| 639 | `MediaWiki\ResourceLoader\WikiModule::preloadTitleInfo` | user | 0.1 | 393.2 µs | 24.6 µs | 5.1 ms | 11.8 ms | 15.00 | 0.06 ms | 85.5% |
| 640 | `MediaWiki\Settings\Config\ConfigSchemaAggregator::addSchema` | user | 3.4 | 768 ns | 3.1 µs | 29.6 µs | 24.7 µs | 15.00 | 0.06 ms | 85.5% |
| 641 | `MediaWiki\Title\NamespaceInfo::getCanonicalIndex` | user | 0.4 | 768 ns | 1.5 µs | 74.4 µs | 126.8 µs | 15.00 | 0.06 ms | 85.5% |
| 642 | `Symfony\Component\Yaml\Inline::parse` | user | — | 6.1 µs | — | 25.1 µs | — | C ≈ 0 | 0.06 ms | 85.6% |
| 643 | `WP_Block_Parser::add_freeform` | user | 7.1 | 1.5 µs | 6.1 µs | 28.5 µs | 65.5 µs | C ≈ 0 | 0.06 ms | 85.6% |
| 644 | `WP_HTML_Tag_Processor::__construct` | user | 35.8 | 96 ns | 384 ns | 27.7 µs | 36.9 µs | 3.80 | 0.06 ms | 85.6% |
| 645 | `WP_HTML_Tag_Processor::next_token` | user | 53.1 | 3.1 µs | 49.2 µs | 73.4 µs | 420.0 µs | 15.00 | 0.06 ms | 85.6% |
| 646 | `WP_HTML_Tag_Processor::set_modifiable_text` | user | 7.0 | 3.1 µs | 24.6 µs | 55.7 µs | 116.0 µs | 8.00 | 0.06 ms | 85.7% |
| 647 | `WP_Interactivity_API::_process_directives` | user | — | 393.2 µs | — | 656.2 µs | — | 15.00 | 0.06 ms | 85.7% |
| 648 | `WP_Object_Cache::set` | user | 25.6 | 384 ns | 3.1 µs | 26.9 µs | 41.2 µs | 3.80 | 0.06 ms | 85.7% |
| 649 | `WP_Theme_JSON::get_block_style_variation_selector` | user | 9.8 | 1.5 µs | 6.1 µs | 33.8 µs | 68.3 µs | C ≈ 0 | 0.06 ms | 85.7% |
| 650 | `WP_Theme_JSON_Resolver::read_json_file` | user | 22.4 | 768 ns | 1.5 µs | 470.4 µs | 459.4 µs | C ≈ 0 | 0.06 ms | 85.8% |
| 651 | `Wikimedia\Mime\MimeAnalyzer::loadFiles` | user | 0.1 | 49.2 µs | 196.6 µs | 204.5 µs | 524.4 µs | 3.80 | 0.06 ms | 85.8% |
| 652 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::get` | user | 44.3 | 768 ns | 3.1 µs | 3.4 ms | 12.4 ms | 5.67 | 0.06 ms | 85.8% |
| 653 | `Wikimedia\Rdbms\Database::getServerName` | user | 27.9 | 384 ns | 384 ns | 19.6 µs | 26.3 µs | 8.00 | 0.06 ms | 85.8% |
| 654 | `Wikimedia\Rdbms\DatabaseMySQL::strencode` | user | 63.1 | 1.5 µs | 3.1 µs | 57.8 µs | 64.9 µs | 15.00 | 0.06 ms | 85.9% |
| 655 | `Wikimedia\Rdbms\LBFactorySimple::getMainLB` | user | 30.3 | 384 ns | 768 ns | 131.1 µs | 918.1 µs | 4.50 | 0.06 ms | 85.9% |
| 656 | `Wikimedia\Rdbms\LoadBalancer::resolveDomainID` | user | 60.6 | 768 ns | 3.1 µs | 30.3 µs | 58.5 µs | 4.50 | 0.06 ms | 85.9% |
| 657 | `Wikimedia\Rdbms\ResultWrapper::fetchRow` | user | 25.3 | 3.1 µs | 12.3 µs | 138.1 µs | 146.5 µs | 15.00 | 0.06 ms | 85.9% |
| 658 | `Wikimedia\RemexHtml\DOM\DOMBuilder::createNode` | user | — | 1.5 µs | — | 26.1 µs | — | 15.00 | 0.06 ms | 86.0% |
| 659 | `Wikimedia\RemexHtml\Serializer\SerializerNode::__construct` | user | — | 192 ns | — | 29.9 µs | — | 3.80 | 0.06 ms | 86.0% |
| 660 | `Wikimedia\RemexHtml\TreeBuilder\CachingStack::getScopeTypesToStack` | user | — | 192 ns | — | 14.1 µs | — | 2.00 | 0.06 ms | 86.0% |
| 661 | `Wikimedia\Stats\StatsUtils::validateLabelKey` | user | 10.5 | 384 ns | 1.5 µs | 25.5 µs | 25.4 µs | 15.00 | 0.06 ms | 86.0% |
| 662 | `array_fill_keys` | built-in | 66.2 | 96 ns | 384 ns | 26.9 µs | 54.2 µs | 3.33 | 0.06 ms | 86.0% |
| 663 | `current_filter` | user | 104.6 | 96 ns | 768 ns | 25.8 µs | 29.0 µs | C ≈ 0 | 0.06 ms | 86.1% |
| 664 | `get_block_editor_server_block_settings` | user | 0.0 | 3.1 ms | 12.6 ms | 12.5 ms | 15.4 ms | C ≈ 0 | 0.06 ms | 86.1% |
| 665 | `includes_url` | user | 13.7 | 6.1 µs | 49.2 µs | 85.6 µs | 206.9 µs | 15.00 | 0.06 ms | 86.1% |
| 666 | `register_post_type` | user | 11.5 | 12.3 µs | 98.3 µs | 257.2 µs | 1.1 ms | 3.33 | 0.06 ms | 86.1% |
| 667 | `urlencode` | built-in | 6.7 | 192 ns | 384 ns | 15.0 µs | 22.7 µs | 3.80 | 0.06 ms | 86.2% |
| 668 | `wfSetVar` | user | — | 384 ns | — | 26.5 µs | — | 5.67 | 0.06 ms | 86.2% |
| 669 | `wfUrlencode` | user | 0.7 | 3.1 µs | 6.1 µs | 28.4 µs | 46.9 µs | 5.67 | 0.06 ms | 86.2% |
| 670 | `wp_apply_typography_support` | user | — | 12.3 µs | — | 87.3 µs | — | 5.67 | 0.06 ms | 86.2% |
| 671 | `wp_maybe_grant_install_languages_cap` | user | 56.8 | 384 ns | 768 ns | 27.0 µs | 33.8 µs | 4.50 | 0.06 ms | 86.3% |
| 672 | `wpdb::_do_query` | user | 11.2 | 196.6 µs | 196.6 µs | 9.2 ms | 25.3 ms | 4.50 | 0.06 ms | 86.3% |
| 673 | `DateTime::createFromFormat` | built-in | 1.2 | 3.1 µs | 6.1 µs | 40.1 µs | 43.1 µs | 1.59 | 0.05 ms | 86.3% |
| 674 | `LocalisationCache::loadCoreData` | user | 0.1 | 196.6 µs | 196.6 µs | 500.0 µs | 832.1 µs | 14.00 | 0.05 ms | 86.3% |
| 675 | `MediaWiki\Language\LanguageCode::bcp47` | user | 3.8 | 3.1 µs | 6.1 µs | 27.9 µs | 48.8 µs | 7.50 | 0.05 ms | 86.4% |
| 676 | `MediaWiki\Parser\Parser::replaceVariables` | user | — | 49.2 µs | — | 8.8 ms | — | 14.00 | 0.05 ms | 86.4% |
| 677 | `MediaWiki\Parser\Parser::setOutputType` | user | — | 768 ns | — | 11.8 µs | — | 7.50 | 0.05 ms | 86.4% |
| 678 | `MediaWiki\Permissions\PermissionManager::getPermissionStatus` | user | 0.1 | 49.2 µs | 98.3 µs | 3.7 ms | 552.2 µs | 14.00 | 0.05 ms | 86.4% |
| 679 | `MediaWiki\ResourceLoader\FileModule::getFileHashes` | user | 8.8 | 49.2 µs | 196.6 µs | 3.0 ms | 6.4 ms | 14.00 | 0.05 ms | 86.5% |
| 680 | `MediaWiki\SpecialPage\SpecialPageFactory::getLocalNameFor` | user | 0.1 | 6.1 µs | 24.6 µs | 1.2 ms | 2.7 ms | 4.25 | 0.05 ms | 86.5% |
| 681 | `MediaWiki\Title\NamespaceInfo::isCapitalized` | user | 1.4 | 3.1 µs | 6.1 µs | 28.0 µs | 101.3 µs | 14.00 | 0.05 ms | 86.5% |
| 682 | `MessageCache::getMessageFromFallbackChain` | user | 31.1 | 98.3 µs | 786.4 µs | 19.9 ms | 49.7 ms | 2.18 | 0.05 ms | 86.5% |
| 683 | `WP_Block_Type_Registry::get_registered` | user | 1.6 | 192 ns | 1.5 µs | 27.9 µs | 8.5 µs | 2.86 | 0.05 ms | 86.5% |
| 684 | `WP_Dependencies::set_group` | user | 142.7 | 48 ns | 384 ns | 23.4 µs | 38.5 µs | C ≈ 0 | 0.05 ms | 86.6% |
| 685 | `WP_Font_Face::build_font_face_css` | user | 54.3 | 768 ns | 3.1 µs | 33.0 µs | 51.3 µs | 2.30 | 0.05 ms | 86.6% |
| 686 | `WP_Font_Face::generate_and_print` | user | 0.6 | 98.3 µs | 786.4 µs | 1.8 ms | 6.7 ms | C ≈ 0 | 0.05 ms | 86.6% |
| 687 | `WP_Hook::resort_active_iterations` | user | 2.6 | 1.5 µs | 6.1 µs | 22.4 µs | 41.2 µs | 14.00 | 0.05 ms | 86.6% |
| 688 | `WP_Query::fill_query_vars` | user | 2.3 | 1.5 µs | 6.1 µs | 36.7 µs | 38.0 µs | 2.62 | 0.05 ms | 86.7% |
| 689 | `WP_REST_Controller::get_context_param` | user | 4.0 | 6.1 µs | 49.2 µs | 785.7 µs | 2.6 ms | 14.00 | 0.05 ms | 86.7% |
| 690 | `WP_Theme_JSON_Resolver::get_merged_data` | user | 0.5 | 1.6 ms | 12.6 ms | 12.7 ms | 67.2 ms | 7.50 | 0.05 ms | 86.7% |
| 691 | `Wikimedia\AtEase\AtEase::restoreWarnings` | user | 30.1 | 3.1 µs | 6.1 µs | 32.7 µs | 75.6 µs | 2.18 | 0.05 ms | 86.7% |
| 692 | `Wikimedia\ObjectCache\WANObjectCache::unwrap` | user | 3.5 | 1.5 µs | 3.1 µs | 134.7 µs | 35.6 µs | 7.50 | 0.05 ms | 86.7% |
| 693 | `Wikimedia\Rdbms\Database::getDBname` | user | 30.0 | 384 ns | 768 ns | 23.3 µs | 34.7 µs | 5.33 | 0.05 ms | 86.8% |
| 694 | `Wikimedia\Rdbms\LoadBalancer::reallyOpenConnection` | user | 0.2 | 786.4 µs | 1.6 ms | 1.5 ms | 6.6 ms | 14.00 | 0.05 ms | 86.8% |
| 695 | `Wikimedia\Rdbms\MysqliResultWrapper::checkFetchError` | user | 26.9 | 768 ns | 3.1 µs | 25.9 µs | 49.5 µs | 2.62 | 0.05 ms | 86.8% |
| 696 | `Wikimedia\Rdbms\Platform\MySQLPlatform::getIdentifierQuoteChar` | user | 247.3 | 48 ns | 96 ns | 32.5 µs | 38.5 µs | 2.86 | 0.05 ms | 86.8% |
| 697 | `Wikimedia\Rdbms\TransactionManager::trxLevel` | user | 130.4 | 96 ns | 192 ns | 28.3 µs | 33.8 µs | 2.08 | 0.05 ms | 86.9% |
| 698 | `Wikimedia\RemexHtml\Serializer\HtmlFormatter::__construct` | user | — | 1.5 µs | — | 29.3 µs | — | 7.50 | 0.05 ms | 86.9% |
| 699 | `Wikimedia\RemexHtml\TreeBuilder\CachingStack::isElementInScope` | user | — | 768 ns | — | 19.2 µs | — | 14.00 | 0.05 ms | 86.9% |
| 700 | `_build_block_template_result_from_file` | user | 2.2 | 196.6 µs | 786.4 µs | 511.6 µs | 1.9 ms | C ≈ 0 | 0.05 ms | 86.9% |
| 701 | `current_theme_supports` | user | 48.8 | 96 ns | 768 ns | 24.1 µs | 31.9 µs | 4.25 | 0.05 ms | 86.9% |
| 702 | `get_admin_page_parent` | user | 12.0 | 192 ns | 1.5 µs | 24.7 µs | 51.3 µs | C ≈ 0 | 0.05 ms | 87.0% |
| 703 | `get_hooked_blocks` | user | 3.7 | 6.1 µs | 12.3 µs | 46.8 µs | 85.6 µs | 2.44 | 0.05 ms | 87.0% |
| 704 | `get_term` | user | 5.5 | 6.1 µs | 49.2 µs | 66.0 µs | 210.9 µs | C ≈ 0 | 0.05 ms | 87.0% |
| 705 | `mbstring_binary_safe_encoding` | user | 19.1 | 96 ns | 384 ns | 34.4 µs | 38.0 µs | C ≈ 0 | 0.05 ms | 87.0% |
| 706 | `vsprintf` | built-in | 10.6 | 384 ns | 1.5 µs | 29.0 µs | 32.7 µs | 5.33 | 0.05 ms | 87.1% |
| 707 | `wfIsDebugRawPage` | user | 5.1 | 192 ns | 768 ns | 14.4 µs | 24.3 µs | C ≈ 0 | 0.05 ms | 87.1% |
| 708 | `wp_add_global_styles_for_blocks` | user | — | 1.6 ms | — | 2.2 ms | — | 14.00 | 0.05 ms | 87.1% |
| 709 | `wp_apply_colors_support` | user | — | 6.1 µs | — | 47.8 µs | — | 5.33 | 0.05 ms | 87.1% |
| 710 | `wp_register_layout_support` | user | 41.8 | 192 ns | 1.5 µs | 31.4 µs | 45.7 µs | 14.00 | 0.05 ms | 87.2% |
| 711 | `wp_register_shadow_support` | user | 41.8 | 192 ns | 768 ns | 32.3 µs | 36.0 µs | C ≈ 0 | 0.05 ms | 87.2% |
| 712 | `MWLBFactory::applyDefaultConfig` | user | 0.1 | 49.2 µs | 98.3 µs | 69.3 µs | 246.4 µs | C ≈ 0 | 0.05 ms | 87.2% |
| 713 | `MediaWiki\Config\GlobalVarConfig::get` | user | 74.5 | 768 ns | 1.5 µs | 70.7 µs | 59.6 µs | 1.16 | 0.05 ms | 87.2% |
| 714 | `MediaWiki\Language\Language::getNsText` | user | 0.4 | 768 ns | 3.1 µs | 61.3 µs | 272.1 µs | 4.00 | 0.05 ms | 87.2% |
| 715 | `MediaWiki\Language\Language::uc` | user | 12.9 | 768 ns | 3.1 µs | 26.2 µs | 41.6 µs | C ≈ 0 | 0.05 ms | 87.3% |
| 716 | `MediaWiki\Page\PageStore::getSelectFields` | user | 0.3 | 6.1 µs | 24.6 µs | 111.2 µs | 397.1 µs | 13.00 | 0.05 ms | 87.3% |
| 717 | `MediaWiki\Parser\BlockLevelPass::doBlockLevels` | user | — | 24.6 µs | — | 113.9 µs | — | C ≈ 0 | 0.05 ms | 87.3% |
| 718 | `MediaWiki\Parser\CoreParserFunctions::register` | user | — | 786.4 µs | — | 1.4 ms | — | C ≈ 0 | 0.05 ms | 87.3% |
| 719 | `MediaWiki\Parser\LinkHolderArray::merge` | user | — | 768 ns | — | 3.1 µs | — | 13.00 | 0.05 ms | 87.3% |
| 720 | `MediaWiki\Parser\Parser::preprocess` | user | — | 196.6 µs | — | 8.9 ms | — | 13.00 | 0.05 ms | 87.4% |
| 721 | `MediaWiki\Parser\ParserOutput::runPipelineInternal` | user | — | 196.6 µs | — | 114.3 ms | — | 13.00 | 0.05 ms | 87.4% |
| 722 | `MediaWiki\Request\WebResponse::setCookie` | user | 0.3 | 24.6 µs | 49.2 µs | 70.8 µs | 231.6 µs | C ≈ 0 | 0.05 ms | 87.4% |
| 723 | `MediaWiki\ResourceLoader\Image::__construct` | user | 14.0 | 3.1 µs | 12.3 µs | 88.0 µs | 162.2 µs | 5.00 | 0.05 ms | 87.4% |
| 724 | `MediaWiki\Skins\Vector\SkinVector22::getTemplateData` | user | — | 100.7 ms | — | 123.0 ms | — | 13.00 | 0.05 ms | 87.4% |
| 725 | `MediaWiki\Title\Title::canExist` | user | 0.9 | 1.5 µs | 3.1 µs | 233.9 µs | 493.9 µs | 5.00 | 0.05 ms | 87.5% |
| 726 | `MessageCache::getMessagePageName` | user | 31.1 | 192 ns | 384 ns | 17.8 µs | 33.6 µs | 2.50 | 0.05 ms | 87.5% |
| 727 | `MessageCache::loadFromDB` | user | 0.1 | 1.6 ms | 3.1 ms | 3.1 ms | 9.2 ms | C ≈ 0 | 0.05 ms | 87.5% |
| 728 | `Skin::doEditSectionLink` | user | — | 196.6 µs | — | 1.5 ms | — | C ≈ 0 | 0.05 ms | 87.5% |
| 729 | `Skin::getOptions` | user | 0.1 | 1.5 µs | 3.1 µs | 22.5 µs | 8.5 µs | 7.00 | 0.05 ms | 87.6% |
| 730 | `WP_Block_Type::prepare_attributes_for_render` | user | — | 3.1 µs | — | 48.1 µs | — | 3.40 | 0.05 ms | 87.6% |
| 731 | `WP_HTML_Tag_Processor::next_tag` | user | 24.8 | 6.1 µs | 49.2 µs | 371.8 µs | 445.5 µs | 3.40 | 0.05 ms | 87.6% |
| 732 | `WP_Paused_Extensions_Storage::is_api_loaded` | user | 33.4 | 192 ns | 1.5 µs | 25.1 µs | 31.5 µs | C ≈ 0 | 0.05 ms | 87.6% |
| 733 | `WP_Theme::cache_get` | user | 28.9 | 1.5 µs | 6.1 µs | 35.5 µs | 54.5 µs | 4.00 | 0.05 ms | 87.6% |
| 734 | `WP_Theme_JSON::sanitize_viewport_settings` | user | 19.0 | 96 ns | 384 ns | 24.8 µs | 23.9 µs | C ≈ 0 | 0.05 ms | 87.7% |
| 735 | `Wikimedia\Minify\JavaScriptMinifier::ensureExpandedStates` | user | 0.0 | 49.2 µs | 393.2 µs | 253.3 µs | 870.6 µs | 3.40 | 0.05 ms | 87.7% |
| 736 | `Wikimedia\Rdbms\LBFactorySimple::getLBsForOwner` | user | 10.1 | 96 ns | 192 ns | 22.2 µs | 29.1 µs | 13.00 | 0.05 ms | 87.7% |
| 737 | `Wikimedia\Rdbms\LoadBalancer::runPrimaryTransactionListenerCallbacks` | user | 0.6 | 6.1 µs | 24.6 µs | 15.9 µs | 72.7 µs | C ≈ 0 | 0.05 ms | 87.7% |
| 738 | `Wikimedia\Rdbms\Platform\SQLPlatform::makeGroupByWithHaving` | user | 26.6 | 384 ns | 384 ns | 23.6 µs | 30.9 µs | 4.00 | 0.05 ms | 87.7% |
| 739 | `Wikimedia\Stats\Sample::__construct` | user | 5.5 | 192 ns | 384 ns | 20.1 µs | 25.6 µs | C ≈ 0 | 0.05 ms | 87.8% |
| 740 | `_register_widget_form_callback` | user | 7.9 | 768 ns | 6.1 µs | 28.6 µs | 48.8 µs | C ≈ 0 | 0.05 ms | 87.8% |
| 741 | `array_walk` | built-in | 2.9 | 12.3 µs | 98.3 µs | 694.9 µs | 505.5 µs | 5.00 | 0.05 ms | 87.8% |
| 742 | `basename` | built-in | 68.9 | 96 ns | 384 ns | 20.6 µs | 36.7 µs | 13.00 | 0.05 ms | 87.8% |
| 743 | `get_stylesheet_directory` | user | 57.4 | 3.1 µs | 24.6 µs | 57.4 µs | 304.7 µs | C ≈ 0 | 0.05 ms | 87.8% |
| 744 | `mysqli_real_escape_string` | built-in | 16.3 | 768 ns | 768 ns | 92.0 µs | 89.5 µs | 5.00 | 0.05 ms | 87.9% |
| 745 | `post_type_supports` | user | 33.0 | 96 ns | 384 ns | 18.6 µs | 24.3 µs | C ≈ 0 | 0.05 ms | 87.9% |
| 746 | `register_post_status` | user | 8.6 | 1.5 µs | 12.3 µs | 28.9 µs | 76.0 µs | 3.40 | 0.05 ms | 87.9% |
| 747 | `wp_get_development_mode` | user | 5.9 | 96 ns | 768 ns | 18.5 µs | 31.0 µs | C ≈ 0 | 0.05 ms | 87.9% |
| 748 | `wp_get_typography_value_and_unit` | user | 7.3 | 1.5 µs | 6.1 µs | 31.3 µs | 147.5 µs | 13.00 | 0.05 ms | 87.9% |
| 749 | `wp_maybe_grant_resume_extensions_caps` | user | 56.8 | 768 ns | 768 ns | 37.6 µs | 55.6 µs | 13.00 | 0.05 ms | 88.0% |
| 750 | `wpdb::check_ascii` | user | 11.7 | 768 ns | 3.1 µs | 29.9 µs | 42.0 µs | C ≈ 0 | 0.05 ms | 88.0% |
| 751 | `LightnCandy\Runtime::m` | user | — | 768 ns | — | 20.8 µs | — | 6.50 | 0.04 ms | 88.0% |
| 752 | `MediaWiki\Cache\LinkCache::addBadLinkObj` | user | 0.1 | 24.6 µs | 49.2 µs | 88.5 µs | 169.6 µs | 12.00 | 0.04 ms | 88.0% |
| 753 | `MediaWiki\Logger\LoggerFactory::getProvider` | user | 5.6 | 192 ns | 384 ns | 57.5 µs | 298.0 µs | 3.75 | 0.04 ms | 88.0% |
| 754 | `MediaWiki\MediaWikiEntryPoint::commitMainTransaction` | user | 0.1 | 786.4 µs | 1.6 ms | 1.6 ms | 3.7 ms | C ≈ 0 | 0.04 ms | 88.1% |
| 755 | `MediaWiki\Message\Message::text` | user | 0.7 | 24.6 µs | 98.3 µs | 13.4 ms | 49.9 ms | 3.20 | 0.04 ms | 88.1% |
| 756 | `MediaWiki\Output\OutputPage::getRlClient` | user | — | 384 ns | — | 11.7 ms | — | C ≈ 0 | 0.04 ms | 88.1% |
| 757 | `MediaWiki\Page\PageStore::getPageByName` | user | 0.2 | 786.4 µs | 1.6 ms | 1.6 ms | 6.1 ms | 12.00 | 0.04 ms | 88.1% |
| 758 | `MediaWiki\Page\PageStore::getPageByNameViaLinkCache` | user | 0.2 | 786.4 µs | 1.6 ms | 1.6 ms | 6.1 ms | 6.50 | 0.04 ms | 88.1% |
| 759 | `MediaWiki\Parser\Parser::handleDoubleUnderscore` | user | — | 12.3 µs | — | 198.2 µs | — | C ≈ 0 | 0.04 ms | 88.2% |
| 760 | `MediaWiki\Parser\Sanitizer::getRecognizedTagData` | user | 0.0 | 768 ns | 49.2 µs | 39.6 µs | 54.8 µs | 12.00 | 0.04 ms | 88.2% |
| 761 | `MediaWiki\Parser\StripState::__construct` | user | — | 1.5 µs | — | 17.8 µs | — | 2.38 | 0.04 ms | 88.2% |
| 762 | `MediaWiki\ResourceLoader\ResourceLoader::makeLoaderRegisterScript` | user | 0.0 | 393.2 µs | 1.6 ms | 480.5 µs | 2.6 ms | C ≈ 0 | 0.04 ms | 88.2% |
| 763 | `MediaWiki\Session\SessionBackend::save` | user | 0.8 | 6.1 µs | 24.6 µs | 483.9 µs | 1.7 ms | C ≈ 0 | 0.04 ms | 88.2% |
| 764 | `MediaWiki\SpecialPage\SpecialPageFactory::getAliasList` | user | 0.1 | 192 ns | 768 ns | 6.9 ms | 1.8 ms | 6.50 | 0.04 ms | 88.3% |
| 765 | `MediaWiki\Tidy\RemexCompatMunger::endTag` | user | — | 6.1 µs | — | 67.5 µs | — | C ≈ 0 | 0.04 ms | 88.3% |
| 766 | `MediaWiki\Title\MediaWikiTitleCodec::getTitleInvalidRegex` | user | 0.8 | 384 ns | 768 ns | 88.8 µs | 766.5 µs | 4.67 | 0.04 ms | 88.3% |
| 767 | `MediaWiki\Title\NamespaceInfo::makeValidNamespace` | user | 2.7 | 384 ns | 1.5 µs | 26.9 µs | 20.2 µs | C ≈ 0 | 0.04 ms | 88.3% |
| 768 | `WP_Block_Patterns_Registry::is_registered` | user | 35.5 | 96 ns | 384 ns | 26.6 µs | 30.1 µs | C ≈ 0 | 0.04 ms | 88.3% |
| 769 | `WP_Duotone::render_duotone_support` | user | — | 768 ns | — | 1.9 ms | — | C ≈ 0 | 0.04 ms | 88.4% |
| 770 | `WP_Font_Face::order_src` | user | 54.3 | 768 ns | 3.1 µs | 30.5 µs | 42.5 µs | 6.50 | 0.04 ms | 88.4% |
| 771 | `WP_Post::filter` | user | 67.0 | 48 ns | 384 ns | 24.4 µs | 39.0 µs | 12.00 | 0.04 ms | 88.4% |
| 772 | `WP_Post_Type::get_default_labels` | user | 11.6 | 96 ns | 384 ns | 139.1 µs | 705.0 µs | C ≈ 0 | 0.04 ms | 88.4% |
| 773 | `WP_Scripts::print_translations` | user | 18.1 | 192 ns | 768 ns | 303.9 µs | 906.5 µs | C ≈ 0 | 0.04 ms | 88.4% |
| 774 | `WP_Style_Engine::parse_block_styles` | user | — | 3.1 µs | — | 53.3 µs | — | 2.57 | 0.04 ms | 88.4% |
| 775 | `WP_Theme_JSON_Resolver::has_same_registered_blocks` | user | 2.8 | 3.1 µs | 6.1 µs | 52.3 µs | 110.1 µs | 12.00 | 0.04 ms | 88.5% |
| 776 | `WP_User::get_data_by` | user | 16.2 | 384 ns | 3.1 µs | 748.6 µs | 1.5 ms | 3.75 | 0.04 ms | 88.5% |
| 777 | `WP_Widget_Factory::_register_widgets` | user | 0.4 | 393.2 µs | 1.6 ms | 451.6 µs | 3.9 ms | C ≈ 0 | 0.04 ms | 88.5% |
| 778 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::updateOpStats` | user | 0.4 | 49.2 µs | 196.6 µs | 784.8 µs | 2.3 ms | 6.50 | 0.04 ms | 88.5% |
| 779 | `Wikimedia\Rdbms\DBConnRef::getSessionLagStatus` | user | 3.1 | 49.2 µs | 98.3 µs | 2.0 ms | 4.1 ms | C ≈ 0 | 0.04 ms | 88.5% |
| 780 | `Wikimedia\Rdbms\Database::commit` | user | 2.0 | 768 ns | 6.1 µs | 509.0 µs | 861.4 µs | 6.50 | 0.04 ms | 88.6% |
| 781 | `Wikimedia\Rdbms\Database::registerTempTables` | user | 27.4 | 768 ns | 1.5 µs | 32.0 µs | 47.0 µs | 3.20 | 0.04 ms | 88.6% |
| 782 | `Wikimedia\Rdbms\Database::selectRow` | user | 0.2 | 393.2 µs | 786.4 µs | 981.3 µs | 2.2 ms | 6.50 | 0.04 ms | 88.6% |
| 783 | `Wikimedia\Rdbms\DatabaseMySQL::mysqlConnect` | user | 0.2 | 393.2 µs | 393.2 µs | 861.6 µs | 957.3 µs | C ≈ 0 | 0.04 ms | 88.6% |
| 784 | `Wikimedia\Rdbms\LBFactory::getMappedDatabase` | user | 29.0 | 12.3 µs | 49.2 µs | 62.0 µs | 969.7 µs | 3.20 | 0.04 ms | 88.6% |
| 785 | `Wikimedia\Rdbms\TransactionManager::pendingWriteCallers` | user | 56.1 | 384 ns | 768 ns | 28.5 µs | 41.1 µs | 3.75 | 0.04 ms | 88.7% |
| 786 | `Wikimedia\RemexHtml\DOM\DOMBuilder::__construct` | user | — | 3.1 µs | — | 46.3 µs | — | 12.00 | 0.04 ms | 88.7% |
| 787 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::preprocess` | user | — | 192 ns | — | 14.1 µs | — | 3.75 | 0.04 ms | 88.7% |
| 788 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::getAppropriateMode` | user | — | 1.5 µs | — | 35.2 µs | — | 3.75 | 0.04 ms | 88.7% |
| 789 | `Wikimedia\Stats\Metrics\BaseMetric::clearLabels` | user | 5.5 | 192 ns | 768 ns | 20.4 µs | 21.9 µs | 4.67 | 0.04 ms | 88.7% |
| 790 | `Wikimedia\Stats\Metrics\CounterMetric::increment` | user | 3.3 | 6.1 µs | 24.6 µs | 31.0 µs | 112.1 µs | C ≈ 0 | 0.04 ms | 88.8% |
| 791 | `Wikimedia\base_convert` | user | 10.4 | 6.1 µs | 12.3 µs | 72.3 µs | 130.1 µs | 2.83 | 0.04 ms | 88.8% |
| 792 | `apply_filters_ref_array` | user | 30.3 | 192 ns | 768 ns | 31.1 µs | 58.5 µs | 2.10 | 0.04 ms | 88.8% |
| 793 | `esc_html` | user | 46.6 | 768 ns | 6.1 µs | 55.5 µs | 207.8 µs | 2.83 | 0.04 ms | 88.8% |
| 794 | `get_object_taxonomies` | user | 6.0 | 3.1 µs | 12.3 µs | 53.9 µs | 55.8 µs | 4.67 | 0.04 ms | 88.8% |
| 795 | `glob` | built-in | 3.0 | 1.5 µs | 3.1 µs | 61.2 µs | 41.5 µs | 3.75 | 0.04 ms | 88.9% |
| 796 | `ignore_user_abort` | built-in | 7.9 | 192 ns | 768 ns | 15.5 µs | 25.8 µs | 6.50 | 0.04 ms | 88.9% |
| 797 | `load_textdomain` | user | 1.3 | 12.3 µs | 49.2 µs | 63.4 µs | 148.0 µs | C ≈ 0 | 0.04 ms | 88.9% |
| 798 | `mysqli_errno` | built-in | 11.2 | 384 ns | 768 ns | 23.5 µs | 20.3 µs | 2.83 | 0.04 ms | 88.9% |
| 799 | `rest_get_endpoint_args_for_schema` | user | 1.8 | 6.1 µs | 24.6 µs | 48.6 µs | 133.1 µs | 12.00 | 0.04 ms | 88.9% |
| 800 | `wp_create_nonce` | user | 4.7 | 12.3 µs | 49.2 µs | 87.6 µs | 299.4 µs | C ≈ 0 | 0.04 ms | 88.9% |
| 801 | `wp_get_block_default_classname` | user | — | 1.5 µs | — | 27.2 µs | — | C ≈ 0 | 0.04 ms | 89.0% |
| 802 | `wp_get_global_settings` | user | 2.3 | 3.1 µs | 12.3 µs | 12.7 ms | 67.2 ms | 12.00 | 0.04 ms | 89.0% |
| 803 | `wp_get_inline_script_tag` | user | 5.3 | 49.2 µs | 196.6 µs | 2.0 ms | 7.8 ms | C ≈ 0 | 0.04 ms | 89.0% |
| 804 | `wp_get_typography_font_size_value` | user | 2.0 | 192 ns | 49.2 µs | 1.9 ms | 8.5 ms | 6.50 | 0.04 ms | 89.0% |
| 805 | `wpdb::add_placeholder_escape` | user | 26.9 | 1.5 µs | 12.3 µs | 60.4 µs | 603.7 µs | 6.50 | 0.04 ms | 89.0% |
| 806 | `wpdb::db_connect` | user | 0.4 | 786.4 µs | 786.4 µs | 1.1 ms | 2.1 ms | C ≈ 0 | 0.04 ms | 89.1% |
| 807 | `WP_User::{closure:WP_User::has_cap():833}` † | user | 63.9 | 96 ns | 384 ns | 127.6 µs | 22.3 µs | 4.14 | 0.04 ms | 89.1% |
| 808 | `MWExceptionHandler::handleError` | user | 0.5 | — | 98.3 µs | — | 708.4 µs | C ≈ 0 | 0.04 ms | 89.1% |
| 809 | `MediaWiki\Context\ContextSource::msg` | user | — | 6.1 µs | — | 41.5 µs | — | 11.00 | 0.04 ms | 89.1% |
| 810 | `MediaWiki\Language\Language::lc` | user | 2.0 | 1.5 µs | 3.1 µs | 25.1 µs | 45.1 µs | 11.00 | 0.04 ms | 89.1% |
| 811 | `MediaWiki\Logger\LegacySpi::getLogger` | user | 5.8 | 768 ns | 6.1 µs | 40.6 µs | 271.4 µs | 4.33 | 0.04 ms | 89.2% |
| 812 | `MediaWiki\Output\OutputPage::getHeadLinksArray` | user | — | 786.4 µs | — | 2.1 ms | — | 11.00 | 0.04 ms | 89.2% |
| 813 | `MediaWiki\Page\PageSelectQueryBuilder::__construct` | user | 0.2 | 3.1 µs | 12.3 µs | 22.2 µs | 60.7 µs | 11.00 | 0.04 ms | 89.2% |
| 814 | `MediaWiki\Page\PageStore::incrementLinkCacheHitOrMiss` | user | 0.2 | 24.6 µs | 98.3 µs | 92.2 µs | 482.8 µs | C ≈ 0 | 0.04 ms | 89.2% |
| 815 | `MediaWiki\Parser\MagicWord::getBaseRegex` | user | — | 192 ns | — | 35.9 µs | — | C ≈ 0 | 0.04 ms | 89.2% |
| 816 | `MediaWiki\Parser\Parser::resetOutput` | user | — | 12.3 µs | — | 62.2 µs | — | C ≈ 0 | 0.04 ms | 89.2% |
| 817 | `MediaWiki\Parser\Parser::setPage` | user | — | 3.1 µs | — | 22.3 µs | — | 11.00 | 0.04 ms | 89.3% |
| 818 | `MediaWiki\ResourceLoader\ImageModule::getImages` | user | 1.2 | 49.2 µs | 393.2 µs | 394.3 µs | 1.5 ms | C ≈ 0 | 0.04 ms | 89.3% |
| 819 | `MediaWiki\ResourceLoader\OOUIIconPackModule::loadOOUIDefinition` | user | 0.9 | 98.3 µs | 196.6 µs | 1.9 ms | 4.5 ms | 3.50 | 0.04 ms | 89.3% |
| 820 | `MediaWiki\Session\SessionManager::getSessionFromInfo` | user | 0.5 | 24.6 µs | 49.2 µs | 882.2 µs | 3.8 ms | C ≈ 0 | 0.04 ms | 89.3% |
| 821 | `Symfony\Component\Yaml\Parser::getCurrentLineIndentation` | user | — | 192 ns | — | 20.9 µs | — | C ≈ 0 | 0.04 ms | 89.3% |
| 822 | `TrivialLanguageConverter::convertSplitTitle` | user | — | 12.3 µs | — | 38.8 µs | — | C ≈ 0 | 0.04 ms | 89.3% |
| 823 | `WP_Block_Metadata_Registry::default_identifier_callback` | user | 41.4 | 384 ns | 1.5 µs | 33.5 µs | 56.7 µs | C ≈ 0 | 0.04 ms | 89.4% |
| 824 | `WP_Font_Face::validate_font_face_declarations` | user | 54.3 | 1.5 µs | 6.1 µs | 35.9 µs | 157.6 µs | 2.25 | 0.04 ms | 89.4% |
| 825 | `WP_HTML_Tag_Processor::matches` | user | 24.4 | 96 ns | 384 ns | 33.2 µs | 41.4 µs | 11.00 | 0.04 ms | 89.4% |
| 826 | `WP_HTML_Tag_Processor::parse_query` | user | 24.8 | 192 ns | 384 ns | 39.8 µs | 36.7 µs | 4.33 | 0.04 ms | 89.4% |
| 827 | `WP_HTML_Tag_Processor::skip_rcdata` | user | 3.4 | 1.5 µs | 12.3 µs | 26.6 µs | 66.1 µs | 4.33 | 0.04 ms | 89.4% |
| 828 | `WP_Object_Cache::add` | user | 16.2 | 768 ns | 6.1 µs | 26.8 µs | 58.2 µs | 11.00 | 0.04 ms | 89.4% |
| 829 | `WP_REST_Request::canonicalize_header_name` | user | 30.6 | 384 ns | 1.5 µs | 23.9 µs | 58.2 µs | C ≈ 0 | 0.04 ms | 89.5% |
| 830 | `WP_Styles::print_inline_style` | user | 8.3 | 384 ns | 1.5 µs | 90.0 µs | 265.3 µs | C ≈ 0 | 0.04 ms | 89.5% |
| 831 | `WP_Theme_JSON::compute_spacing_sizes` | user | 0.8 | 24.6 µs | 196.6 µs | 122.6 µs | 344.8 µs | 2.25 | 0.04 ms | 89.5% |
| 832 | `WP_Theme_JSON::get_setting_nodes` | user | 16.2 | 384 ns | 1.5 µs | 34.7 µs | 32.1 µs | 4.33 | 0.04 ms | 89.5% |
| 833 | `Wikimedia\ObjectCache\WANObjectCache::makeKey` | user | 6.2 | 3.1 µs | 6.1 µs | 31.2 µs | 62.7 µs | 6.00 | 0.04 ms | 89.5% |
| 834 | `Wikimedia\Parsoid\Wt2Html\TreeBuilder\DOMBuilder::createDocument` | user | — | 12.3 µs | — | 218.6 µs | — | 11.00 | 0.04 ms | 89.6% |
| 835 | `Wikimedia\Rdbms\LBFactory::executePostTransactionCallbacks` | user | 0.6 | 49.2 µs | 196.6 µs | 135.8 µs | 461.1 µs | C ≈ 0 | 0.04 ms | 89.6% |
| 836 | `Wikimedia\Rdbms\ResultWrapper::numRows` | user | 29.7 | 768 ns | 3.1 µs | 27.4 µs | 46.4 µs | 2.67 | 0.04 ms | 89.6% |
| 837 | `Wikimedia\RemexHtml\Serializer\Serializer::startDocument` | user | — | 1.5 µs | — | 63.2 µs | — | 11.00 | 0.04 ms | 89.6% |
| 838 | `Wikimedia\RemexHtml\Tokenizer\PlainAttributes::__construct` | user | — | 96 ns | — | 19.8 µs | — | 2.25 | 0.04 ms | 89.6% |
| 839 | `Wikimedia\RemexHtml\TreeBuilder\ActiveFormattingElements::removeFromNoahList` | user | — | 1.5 µs | — | 21.0 µs | — | C ≈ 0 | 0.04 ms | 89.6% |
| 840 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::reset` | user | — | 3.1 µs | — | 35.8 µs | — | 11.00 | 0.04 ms | 89.7% |
| 841 | `Wikimedia\RemexHtml\TreeBuilder\Element::getNoahKey` | user | — | 768 ns | — | 27.2 µs | — | C ≈ 0 | 0.04 ms | 89.7% |
| 842 | `_wp_add_global_attributes` | user | 44.6 | 384 ns | 1.5 µs | 33.8 µs | 36.6 µs | C ≈ 0 | 0.04 ms | 89.7% |
| 843 | `_wp_timezone_choice_usort_callback` | user | 99.5 | 192 ns | 768 ns | 36.8 µs | 58.1 µs | 2.67 | 0.04 ms | 89.7% |
| 844 | `apply_block_hooks_to_content` | user | 3.7 | 49.2 µs | 393.2 µs | 462.2 µs | 1.3 ms | 11.00 | 0.04 ms | 89.7% |
| 845 | `ent2ncr` | user | 2.9 | 768 ns | 12.3 µs | 24.4 µs | 136.4 µs | C ≈ 0 | 0.04 ms | 89.7% |
| 846 | `get_current_user_id` | user | 9.8 | 768 ns | 6.1 µs | 42.6 µs | 71.4 µs | 11.00 | 0.04 ms | 89.8% |
| 847 | `get_site_transient` | user | 5.0 | 12.3 µs | 98.3 µs | 1.1 ms | 2.3 ms | 11.00 | 0.04 ms | 89.8% |
| 848 | `getrusage` | built-in | 0.1 | 3.1 µs | 6.1 µs | 24.6 µs | 46.0 µs | 1.42 | 0.04 ms | 89.8% |
| 849 | `map_deep` | user | 71.7 | 192 ns | 768 ns | 193.5 µs | 1.7 ms | 6.00 | 0.04 ms | 89.8% |
| 850 | `mysqli::real_connect` | built-in | 0.2 | 393.2 µs | 393.2 µs | 836.9 µs | 878.8 µs | 1.12 | 0.04 ms | 89.8% |
| 851 | `register_core_block_types_from_metadata` | user | 0.4 | 786.4 µs | 6.3 ms | 1.2 ms | 10.1 ms | C ≈ 0 | 0.04 ms | 89.8% |
| 852 | `register_meta` | user | 2.2 | 12.3 µs | 49.2 µs | 68.8 µs | 166.3 µs | C ≈ 0 | 0.04 ms | 89.9% |
| 853 | `wp_get_current_user` | user | 81.3 | 192 ns | 1.5 µs | 1.5 ms | 5.1 ms | 11.00 | 0.04 ms | 89.9% |
| 854 | `wp_register_background_support` | user | 41.8 | 48 ns | 192 ns | 15.1 µs | 25.6 µs | C ≈ 0 | 0.04 ms | 89.9% |
| 855 | `wp_register_custom_classname_support` | user | 41.8 | 192 ns | 1.5 µs | 23.0 µs | 55.9 µs | 3.50 | 0.04 ms | 89.9% |
| 856 | `{closure} InTableText.php:21` | user | — | — | — | — | — | C ≈ 0 | 0.04 ms | 89.9% |
| 857 | `{closure} Runtime.php:457` | user | — | — | — | — | — | C ≈ 0 | 0.04 ms | 90.0% |
| 858 | `WP_Query::{closure:WP_Query::generate_cache_key():5087}` † | user | 55.8 | 24 ns | 768 ns | 72.6 µs | 31.6 µs | 4.51 | 0.04 ms | 90.0% |
| 859 | `DOMNode::insertBefore` | built-in | — | 384 ns | — | 39.3 µs | — | 2.80 | 0.04 ms | 90.0% |
| 860 | `FileContentsHasher::getFileContentsHash` | user | 22.7 | 24.6 µs | 49.2 µs | 2.9 ms | 6.2 ms | 5.50 | 0.04 ms | 90.0% |
| 861 | `LocalisationCache::loadItem` | user | 0.4 | 393.2 µs | 786.4 µs | 6.3 ms | 19.6 ms | 5.50 | 0.04 ms | 90.0% |
| 862 | `MediaWiki\Auth\AuthManager::providerArrayFromSpecs` | user | — | 49.2 µs | — | 168.4 µs | — | C ≈ 0 | 0.04 ms | 90.0% |
| 863 | `MediaWiki\Context\RequestContext::getTitle` | user | — | 192 ns | — | 16.1 µs | — | 3.25 | 0.04 ms | 90.0% |
| 864 | `MediaWiki\HookContainer\HookRunner::onInternalParseBeforeLinks` | user | — | 1.5 µs | — | 20.3 µs | — | 4.00 | 0.04 ms | 90.1% |
| 865 | `MediaWiki\Language\Language::formatNumInternal` | user | — | 6.1 µs | — | 171.9 µs | — | 2.12 | 0.04 ms | 90.1% |
| 866 | `MediaWiki\Linker\Linker::tooltipAndAccesskeyAttribs` | user | — | 196.6 µs | — | 5.1 ms | — | C ≈ 0 | 0.04 ms | 90.1% |
| 867 | `MediaWiki\OutputTransform\DefaultOutputPipelineFactory::buildPipeline` | user | — | 196.6 µs | — | 262.5 µs | — | C ≈ 0 | 0.04 ms | 90.1% |
| 868 | `MediaWiki\OutputTransform\Stages\DeduplicateStyles::transformText` | user | — | 3.1 µs | — | 22.7 µs | — | 10.00 | 0.04 ms | 90.1% |
| 869 | `MediaWiki\OutputTransform\Stages\HandleSectionLinks::resolveSkin` | user | — | 3.1 µs | — | 262.8 µs | — | 10.00 | 0.04 ms | 90.1% |
| 870 | `MediaWiki\OutputTransform\Stages\HydrateHeaderPlaceholders::transformText` | user | — | 1.5 µs | — | 18.8 µs | — | 10.00 | 0.04 ms | 90.2% |
| 871 | `MediaWiki\Output\OutputPage::headElement` | user | — | 12.6 ms | — | 18.8 ms | — | C ≈ 0 | 0.04 ms | 90.2% |
| 872 | `MediaWiki\Page\PageStore::newSelectQueryBuilder` | user | 0.2 | 6.1 µs | 49.2 µs | 47.6 µs | 235.5 µs | 10.00 | 0.04 ms | 90.2% |
| 873 | `MediaWiki\Parser\MagicWordFactory::get` | user | — | 768 ns | — | 865.4 µs | — | 2.29 | 0.04 ms | 90.2% |
| 874 | `MediaWiki\Parser\Parser::getExternalLinkRel` | user | — | 12.3 µs | — | 59.3 µs | — | C ≈ 0 | 0.04 ms | 90.2% |
| 875 | `MediaWiki\Parser\ParserOutput::__construct` | user | 0.1 | 12.3 µs | 24.6 µs | 55.1 µs | 83.6 µs | 3.25 | 0.04 ms | 90.2% |
| 876 | `MediaWiki\Parser\ParserOutput::resetParseStartTime` | user | 0.1 | 6.1 µs | 24.6 µs | 34.9 µs | 61.6 µs | 10.00 | 0.04 ms | 90.2% |
| 877 | `MediaWiki\Parser\Sanitizer::removeSomeTags` | user | — | 786.4 µs | — | 1.7 ms | — | C ≈ 0 | 0.04 ms | 90.3% |
| 878 | `MediaWiki\Registration\ExtensionProcessor::extractInfo` | user | 0.5 | 49.2 µs | 196.6 µs | 231.1 µs | 464.6 µs | 5.50 | 0.04 ms | 90.3% |
| 879 | `MediaWiki\Registration\ExtensionProcessor::extractResourceLoaderModules` | user | 0.5 | 3.1 µs | 12.3 µs | 28.0 µs | 64.7 µs | 10.00 | 0.04 ms | 90.3% |
| 880 | `MediaWiki\Request\WebRequest::getRawVal` | user | 3.3 | 384 ns | 1.5 µs | 20.4 µs | 25.4 µs | 5.50 | 0.04 ms | 90.3% |
| 881 | `MediaWiki\ResourceLoader\Module::getVersionHash` | user | 10.3 | 98.3 µs | 393.2 µs | 466.8 ms | 1.34 s | 2.80 | 0.04 ms | 90.3% |
| 882 | `MediaWiki\Skin\SkinComponentRegistry::registerComponent` | user | — | 12.3 µs | — | 1.3 ms | — | C ≈ 0 | 0.04 ms | 90.3% |
| 883 | `MediaWiki\Skins\Vector\FeatureManagement\FeatureManager::isFeatureEnabled` | user | — | 12.3 µs | — | 272.9 µs | — | C ≈ 0 | 0.04 ms | 90.4% |
| 884 | `MediaWiki\Skins\Vector\FeatureManagement\FeatureManagerFactory::createFeatureManager` | user | — | 393.2 µs | — | 543.1 µs | — | C ≈ 0 | 0.04 ms | 90.4% |
| 885 | `MediaWiki\SpecialPage\SpecialPageFactory::resolveAlias` | user | — | 6.1 µs | — | 6.9 ms | — | C ≈ 0 | 0.04 ms | 90.4% |
| 886 | `MediaWiki\Specials\SpecialVersion::getExternalLibraries` | user | — | 12.6 ms | — | 13.9 ms | — | C ≈ 0 | 0.04 ms | 90.4% |
| 887 | `MediaWiki\Title\TitleValue::__construct` | user | 0.4 | 3.1 µs | 12.3 µs | 102.2 µs | 105.7 µs | 10.00 | 0.04 ms | 90.4% |
| 888 | `MediaWiki\User\User::load` | user | 0.8 | 96 ns | 1.5 µs | 691.5 µs | 516.9 µs | 5.50 | 0.04 ms | 90.4% |
| 889 | `OOUI\Tag::addClasses` | user | — | 768 ns | — | 9.5 µs | — | 10.00 | 0.04 ms | 90.5% |
| 890 | `SectionProfiler::getFunctionStats` | user | — | 1.5 µs | — | 25.9 µs | — | 10.00 | 0.04 ms | 90.5% |
| 891 | `Symfony\Component\Yaml\Parser::isCurrentLineBlank` | user | — | 384 ns | — | 1.5 µs | — | C ≈ 0 | 0.04 ms | 90.5% |
| 892 | `Symfony\Component\Yaml\Parser::moveToNextLine` | user | — | 192 ns | — | 6.0 µs | — | 10.00 | 0.04 ms | 90.5% |
| 893 | `Symfony\Component\Yaml\Parser::parseValue` | user | — | 6.1 µs | — | 29.1 µs | — | C ≈ 0 | 0.04 ms | 90.5% |
| 894 | `WP::parse_request` | user | 0.1 | 98.3 µs | 393.2 µs | 189.0 µs | 660.7 µs | 4.00 | 0.04 ms | 90.5% |
| 895 | `WP_Block::__construct` | user | — | 3.1 µs | — | 63.4 µs | — | 5.50 | 0.04 ms | 90.5% |
| 896 | `WP_Block::refresh_parsed_block_dependents` | user | — | 384 ns | — | 58.0 µs | — | 10.00 | 0.04 ms | 90.6% |
| 897 | `WP_Comment_Query::get_comments` | user | 1.3 | 196.6 µs | 393.2 µs | 1.7 ms | 1.1 ms | 10.00 | 0.04 ms | 90.6% |
| 898 | `WP_Font_Face::get_css` | user | 0.6 | 24.6 µs | 98.3 µs | 883.2 µs | 3.4 ms | 4.00 | 0.04 ms | 90.6% |
| 899 | `WP_HTML_Tag_Processor::get_attribute` | user | 49.8 | 384 ns | 3.1 µs | 36.8 µs | 73.2 µs | 1.90 | 0.04 ms | 90.6% |
| 900 | `WP_HTML_Tag_Processor::get_enqueued_attribute_value` | user | 50.4 | 96 ns | 384 ns | 30.2 µs | 50.1 µs | 10.00 | 0.04 ms | 90.6% |
| 901 | `WP_List_Table::single_row_columns` | user | 0.8 | 786.4 µs | 6.3 ms | 1.8 ms | 10.2 ms | 3.25 | 0.04 ms | 90.6% |
| 902 | `WP_Locale::init` | user | 0.4 | 49.2 µs | 393.2 µs | 140.3 µs | 832.4 µs | C ≈ 0 | 0.04 ms | 90.7% |
| 903 | `WP_Post_Type::add_rewrite_rules` | user | 11.5 | 96 ns | 768 ns | 17.0 µs | 33.6 µs | C ≈ 0 | 0.04 ms | 90.7% |
| 904 | `WP_Post_Type::add_supports` | user | 11.5 | 1.5 µs | 6.1 µs | 47.4 µs | 74.4 µs | 5.50 | 0.04 ms | 90.7% |
| 905 | `WP_REST_Server::dispatch` | user | 1.0 | 786.4 µs | 6.3 ms | 23.2 ms | 91.9 ms | C ≈ 0 | 0.04 ms | 90.7% |
| 906 | `WP_REST_Server::match_request_to_handler` | user | 1.0 | 393.2 µs | 1.6 ms | 876.8 µs | 3.6 ms | 10.00 | 0.04 ms | 90.7% |
| 907 | `WP_Tax_Query::transform_query` | user | 0.8 | 196.6 µs | 786.4 µs | 1.5 ms | 2.6 ms | C ≈ 0 | 0.04 ms | 90.7% |
| 908 | `WP_Theme_JSON::get_layout_styles` | user | 1.6 | 1.5 µs | 12.3 µs | 553.0 µs | 2.4 ms | C ≈ 0 | 0.04 ms | 90.8% |
| 909 | `WP_Theme_JSON::get_property_value` | user | 174.4 | 192 ns | 1.5 µs | 30.3 µs | 43.3 µs | 5.50 | 0.04 ms | 90.8% |
| 910 | `WP_Widget::_register` | user | 6.5 | 12.3 µs | 98.3 µs | 76.8 µs | 386.8 µs | 10.00 | 0.04 ms | 90.8% |
| 911 | `Wikimedia\ObjectCache\WANObjectCache::set` | user | 2.9 | 49.2 µs | 196.6 µs | 126.9 µs | 672.2 µs | C ≈ 0 | 0.04 ms | 90.8% |
| 912 | `Wikimedia\Rdbms\DatabaseMySQL::open` | user | 0.2 | 786.4 µs | 1.6 ms | 1.3 ms | 2.7 ms | C ≈ 0 | 0.04 ms | 90.8% |
| 913 | `Wikimedia\Rdbms\LoadBalancer::getMaintenanceConnectionRef` | user | 0.7 | 12.3 µs | 49.2 µs | 35.0 µs | 814.9 µs | 4.00 | 0.04 ms | 90.8% |
| 914 | `Wikimedia\Rdbms\TransactionManager::pendingPreCommitCallbackCallers` | user | 27.4 | 768 ns | 1.5 µs | 29.3 µs | 48.7 µs | 2.29 | 0.04 ms | 90.8% |
| 915 | `Wikimedia\RemexHtml\Serializer\HtmlFormatter::element` | user | — | 3.1 µs | — | 29.4 µs | — | 10.00 | 0.04 ms | 90.9% |
| 916 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::execute` | user | — | 98.3 µs | — | 51.5 ms | — | 2.29 | 0.04 ms | 90.9% |
| 917 | `Wikimedia\ScopedCallback::newScopedIgnoreUserAbort` | user | 3.8 | 1.5 µs | 6.1 µs | 21.8 µs | 53.6 µs | 10.00 | 0.04 ms | 90.9% |
| 918 | `Wikimedia\Stats\Metrics\CounterMetric::fresh` | user | 4.0 | 768 ns | 3.1 µs | 13.7 µs | 40.5 µs | C ≈ 0 | 0.04 ms | 90.9% |
| 919 | `Wikimedia\Stats\StatsCache::cacheKey` | user | 6.7 | 96 ns | 384 ns | 20.0 µs | 18.4 µs | 5.50 | 0.04 ms | 90.9% |
| 920 | `Wikimedia\Stats\StatsUtils::validateLabelValue` | user | 10.5 | 96 ns | 192 ns | 1.1 µs | 22.7 µs | 5.50 | 0.04 ms | 90.9% |
| 921 | `Wikimedia\Stats\StatsUtils::validateMetricName` | user | 5.5 | 768 ns | 3.1 µs | 24.9 µs | 38.4 µs | 4.00 | 0.04 ms | 91.0% |
| 922 | `_get_non_cached_ids` | user | 10.0 | 1.5 µs | 6.1 µs | 35.5 µs | 153.5 µs | 4.00 | 0.04 ms | 91.0% |
| 923 | `_load_script_textdomain_from_src` | user | 4.6 | 49.2 µs | 196.6 µs | 281.1 µs | 862.3 µs | 4.00 | 0.04 ms | 91.0% |
| 924 | `_wp_scripts_maybe_doing_it_wrong` | user | 91.7 | 192 ns | 1.5 µs | 32.8 µs | 39.7 µs | 5.50 | 0.04 ms | 91.0% |
| 925 | `array_intersect` | built-in | 102.8 | 384 ns | 768 ns | 35.7 µs | 34.9 µs | 1.41 | 0.04 ms | 91.0% |
| 926 | `array_reduce` | built-in | 7.5 | 384 ns | 3.1 µs | 91.0 ms | 454.1 ms | 5.50 | 0.04 ms | 91.0% |
| 927 | `define` | built-in | 59.6 | 96 ns | 384 ns | 21.5 µs | 39.8 µs | 5.50 | 0.04 ms | 91.0% |
| 928 | `get_avatar_data` | user | 1.3 | 49.2 µs | 196.6 µs | 193.0 µs | 573.9 µs | C ≈ 0 | 0.04 ms | 91.1% |
| 929 | `header` | built-in | 3.4 | 768 ns | 1.5 µs | 28.0 µs | 11.9 µs | 5.50 | 0.04 ms | 91.1% |
| 930 | `html_entity_decode` | built-in | 69.5 | 48 ns | 192 ns | 22.0 µs | 22.6 µs | 3.25 | 0.04 ms | 91.1% |
| 931 | `mb_strtolower` | built-in | 8.8 | 192 ns | 768 ns | 28.0 µs | 28.8 µs | 4.00 | 0.04 ms | 91.1% |
| 932 | `metadata_exists` | user | 6.8 | 1.5 µs | 12.3 µs | 35.3 µs | 71.3 µs | C ≈ 0 | 0.04 ms | 91.1% |
| 933 | `rest_validate_value_from_schema` | user | 1.8 | 768 ns | 12.3 µs | 69.0 µs | 87.5 µs | 2.80 | 0.04 ms | 91.1% |
| 934 | `sanitize_term_field` | user | 45.8 | 192 ns | 1.5 µs | 200.6 µs | 668.3 µs | 5.50 | 0.04 ms | 91.2% |
| 935 | `strip_tags` | built-in | 20.1 | 192 ns | 384 ns | 204.2 µs | 191.9 µs | 3.25 | 0.04 ms | 91.2% |
| 936 | `wp_date` | user | 2.2 | 24.6 µs | 196.6 µs | 213.5 µs | 396.1 µs | 10.00 | 0.04 ms | 91.2% |
| 937 | `wp_mark_auto_generate_control_attributes` | user | 41.8 | 96 ns | 768 ns | 29.5 µs | 24.7 µs | 5.50 | 0.04 ms | 91.2% |
| 938 | `wp_register_border_support` | user | 41.8 | 768 ns | 3.1 µs | 34.7 µs | 53.2 µs | 4.00 | 0.04 ms | 91.2% |
| 939 | `wp_salt` | user | 5.4 | 768 ns | 3.1 µs | 63.0 µs | 162.1 µs | 10.00 | 0.04 ms | 91.2% |
| 940 | `wp_scripts` | user | 10.4 | 96 ns | 768 ns | 3.5 ms | 17.2 ms | C ≈ 0 | 0.04 ms | 91.3% |
| 941 | `wp_timezone_string` | user | 11.4 | 12.3 µs | 98.3 µs | 74.2 µs | 353.2 µs | 10.00 | 0.04 ms | 91.3% |
| 942 | `Composer\Autoload\ClassLoader::loadClass` | user | 4.9 | 3.1 µs | 24.6 µs | 110.0 µs | 7.1 ms | 1.80 | 0.03 ms | 91.3% |
| 943 | `LocalisationCache::isExpired` | user | 0.1 | 3.1 ms | 6.3 ms | 5.1 ms | 15.1 ms | C ≈ 0 | 0.03 ms | 91.3% |
| 944 | `MediaWiki\Api\ApiResult::validateValue` | user | 4.1 | 1.5 µs | 6.1 µs | 4.4 ms | 1.1 ms | 5.00 | 0.03 ms | 91.3% |
| 945 | `MediaWiki\Cache\LinkCache::getCacheKey` | user | 0.8 | 6.1 µs | 24.6 µs | 558.1 µs | 2.5 ms | 1.73 | 0.03 ms | 91.3% |
| 946 | `MediaWiki\Cache\LinkCache::getPersistentCacheKey` | user | 0.2 | 12.3 µs | 49.2 µs | 53.2 µs | 144.7 µs | C ≈ 0 | 0.03 ms | 91.3% |
| 947 | `MediaWiki\Languages\LanguageFactory::getRawLanguage` | user | 31.0 | 3.1 µs | 12.3 µs | 285.9 µs | 1.7 ms | 9.00 | 0.03 ms | 91.4% |
| 948 | `MediaWiki\Languages\LanguageNameUtils::getLanguageNamesUncached` | user | 0.0 | 196.6 µs | 196.6 µs | 309.4 µs | 290.9 µs | 3.67 | 0.03 ms | 91.4% |
| 949 | `MediaWiki\Message\Message::page` | user | 0.2 | 192 ns | 1.5 µs | 19.3 µs | 3.6 µs | 5.00 | 0.03 ms | 91.4% |
| 950 | `MediaWiki\Message\Message::plain` | user | 30.4 | 3.1 µs | 12.3 µs | 1.4 ms | 2.3 ms | 9.00 | 0.03 ms | 91.4% |
| 951 | `MediaWiki\Output\OutputPage::addParserOutputMetadata` | user | — | 98.3 µs | — | 170.6 µs | — | 9.00 | 0.03 ms | 91.4% |
| 952 | `MediaWiki\Parser\MagicWordArray::matchStartToEnd` | user | — | 768 ns | — | 256.8 µs | — | C ≈ 0 | 0.03 ms | 91.4% |
| 953 | `MediaWiki\Parser\PPNode_Hash_Tree::splitRawTemplate` | user | — | 3.1 µs | — | 21.5 µs | — | 2.60 | 0.03 ms | 91.4% |
| 954 | `MediaWiki\Parser\Parser::expandMagicVariable` | user | — | 24.6 µs | — | 173.7 µs | — | 3.67 | 0.03 ms | 91.4% |
| 955 | `MediaWiki\Parser\Parser::handleHeadings` | user | — | 12.3 µs | — | 51.5 µs | — | 1.67 | 0.03 ms | 91.5% |
| 956 | `MediaWiki\Parser\Parsoid\PageBundleParserOutputConverter::hasPageBundle` | user | — | 768 ns | — | 21.3 µs | — | 9.00 | 0.03 ms | 91.5% |
| 957 | `MediaWiki\Parser\Sanitizer::internalRemoveHtmlTags` | user | — | 6.1 µs | — | 462.2 µs | — | 2.33 | 0.03 ms | 91.5% |
| 958 | `MediaWiki\Registration\ExtensionRegistry::loadFromQueue` | user | 0.1 | 1.6 ms | 3.1 ms | 2.7 ms | 4.6 ms | C ≈ 0 | 0.03 ms | 91.5% |
| 959 | `MediaWiki\Request\WebRequest::getSession` | user | 0.5 | 24.6 µs | 98.3 µs | 1.4 ms | 5.5 ms | C ≈ 0 | 0.03 ms | 91.5% |
| 960 | `MediaWiki\ResourceLoader\ClientHtml::makeLoad` | user | — | 98.3 µs | — | 1.5 ms | — | 5.00 | 0.03 ms | 91.5% |
| 961 | `MediaWiki\ResourceLoader\OOUIImageModule::getThemePaths` | user | 2.8 | 12.3 µs | 49.2 µs | 34.2 µs | 201.7 µs | C ≈ 0 | 0.03 ms | 91.5% |
| 962 | `MediaWiki\Storage\NameTableStoreFactory::get` | user | 0.4 | 3.1 µs | 12.3 µs | 24.0 µs | 81.5 µs | C ≈ 0 | 0.03 ms | 91.6% |
| 963 | `MediaWiki\Tidy\RemexCompatMunger::getParentForInsert` | user | — | 384 ns | — | 24.0 µs | — | 3.00 | 0.03 ms | 91.6% |
| 964 | `MediaWiki\Tidy\RemexCompatMunger::startDocument` | user | — | 3.1 µs | — | 21.1 µs | — | C ≈ 0 | 0.03 ms | 91.6% |
| 965 | `MediaWiki\Title\Title::makeName` | user | 0.2 | 3.1 µs | 24.6 µs | 35.7 µs | 75.4 µs | C ≈ 0 | 0.03 ms | 91.6% |
| 966 | `MediaWiki\User\Options\UserOptionsManager::getOption` | user | 0.0 | 24.6 µs | 786.4 µs | 486.8 µs | 1.3 ms | C ≈ 0 | 0.03 ms | 91.6% |
| 967 | `SkinTemplate::buildContentNavigationUrlsInternal` | user | — | 6.3 ms | — | 15.4 ms | — | 5.00 | 0.03 ms | 91.6% |
| 968 | `Symfony\Component\Yaml\Parser::parseBlock` | user | — | 98.3 µs | — | 931.1 µs | — | C ≈ 0 | 0.03 ms | 91.6% |
| 969 | `WP_HTML_Tag_Processor::escape_javascript_script_contents` | user | 5.3 | 384 ns | 3.1 µs | 40.7 µs | 50.1 µs | C ≈ 0 | 0.03 ms | 91.7% |
| 970 | `WP_HTML_Tag_Processor::get_modifiable_text` | user | 10.6 | 1.5 µs | 12.3 µs | 29.2 µs | 80.1 µs | 9.00 | 0.03 ms | 91.7% |
| 971 | `WP_Posts_List_Table::inline_edit` | user | 0.0 | 12.6 ms | 50.3 ms | 19.1 ms | 59.7 ms | C ≈ 0 | 0.03 ms | 91.7% |
| 972 | `WP_REST_Controller::get_fields_for_response` | user | 4.1 | 6.1 µs | 49.2 µs | 128.1 µs | 500.6 µs | 9.00 | 0.03 ms | 91.7% |
| 973 | `WP_Taxonomy::__construct` | user | 5.8 | 12.3 µs | 49.2 µs | 201.8 µs | 926.7 µs | C ≈ 0 | 0.03 ms | 91.7% |
| 974 | `WP_Theme_JSON::compute_preset_classes` | user | 0.2 | 1.5 µs | 6.1 µs | 301.1 µs | 1.2 ms | C ≈ 0 | 0.03 ms | 91.7% |
| 975 | `WP_Theme_JSON::to_ruleset` | user | 8.3 | 768 ns | 3.1 µs | 94.0 µs | 170.6 µs | 5.00 | 0.03 ms | 91.7% |
| 976 | `WP_Theme_JSON_Resolver::get_core_data` | user | 0.5 | 3.1 µs | 1.6 ms | 921.8 µs | 3.7 ms | C ≈ 0 | 0.03 ms | 91.8% |
| 977 | `WP_User::__construct` | user | 7.2 | 768 ns | 6.1 µs | 38.3 µs | 200.9 µs | 3.67 | 0.03 ms | 91.8% |
| 978 | `WP_Widget::get_settings` | user | 6.5 | 6.1 µs | 24.6 µs | 38.5 µs | 120.7 µs | 9.00 | 0.03 ms | 91.8% |
| 979 | `Wikimedia\ObjectCache\BagOStuff::__construct` | user | 1.2 | 6.1 µs | 24.6 µs | 88.8 µs | 385.4 µs | 9.00 | 0.03 ms | 91.8% |
| 980 | `Wikimedia\ObjectCache\WANObjectCache::isAcceptablyFreshValue` | user | 0.6 | 768 ns | 3.1 µs | 20.3 µs | 27.6 µs | 2.60 | 0.03 ms | 91.8% |
| 981 | `Wikimedia\ObjectFactory\ObjectFactory::expandClosures` | user | 1.2 | 768 ns | 3.1 µs | 15.2 µs | 25.7 µs | C ≈ 0 | 0.03 ms | 91.8% |
| 982 | `Wikimedia\Rdbms\DBConnRef::writesPending` | user | 3.1 | 3.1 µs | 12.3 µs | 32.2 µs | 62.2 µs | 3.67 | 0.03 ms | 91.8% |
| 983 | `Wikimedia\Rdbms\Database::runOnTransactionIdleCallbacks` | user | 1.0 | 6.1 µs | 24.6 µs | 32.7 µs | 134.0 µs | C ≈ 0 | 0.03 ms | 91.9% |
| 984 | `Wikimedia\Rdbms\Platform\SQLPlatform::normalizeOptions` | user | 25.4 | 384 ns | 768 ns | 19.4 µs | 35.1 µs | 3.00 | 0.03 ms | 91.9% |
| 985 | `Wikimedia\RemexHtml\DOM\DOMBuilder::insertElement` | user | — | 3.1 µs | — | 50.6 µs | — | 3.00 | 0.03 ms | 91.9% |
| 986 | `Wikimedia\RemexHtml\Serializer\Serializer::__construct` | user | — | 384 ns | — | 22.0 µs | — | 2.33 | 0.03 ms | 91.9% |
| 987 | `Wikimedia\RemexHtml\TreeBuilder\ActiveFormattingElements::push` | user | — | 3.1 µs | — | 28.8 µs | — | 9.00 | 0.03 ms | 91.9% |
| 988 | `Wikimedia\RemexHtml\TreeBuilder\AfterHead::startTag` | user | — | 12.3 µs | — | 35.7 µs | — | 5.00 | 0.03 ms | 91.9% |
| 989 | `Wikimedia\RemexHtml\TreeBuilder\BeforeHtml::startTag` | user | — | 49.2 µs | — | 163.9 µs | — | 9.00 | 0.03 ms | 91.9% |
| 990 | `Wikimedia\RemexHtml\TreeBuilder\CachingStack::length` | user | — | 384 ns | — | 17.9 µs | — | 5.00 | 0.03 ms | 91.9% |
| 991 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::endTag` | user | — | 12.3 µs | — | 164.0 µs | — | 2.33 | 0.03 ms | 92.0% |
| 992 | `Wikimedia\Stats\BufferingStatsdDataFactory::updateCount` | user | 4.0 | 384 ns | 1.5 µs | 4.5 µs | 24.4 µs | 9.00 | 0.03 ms | 92.0% |
| 993 | `Wikimedia\Stats\StatsFactory::newNull` | user | 1.1 | 3.1 µs | 12.3 µs | 61.2 µs | 281.5 µs | 9.00 | 0.03 ms | 92.0% |
| 994 | `_get_wptexturize_split_regex` | user | 17.4 | 192 ns | 768 ns | 34.0 µs | 25.8 µs | 9.00 | 0.03 ms | 92.0% |
| 995 | `_register_core_block_patterns_and_categories` | user | 0.4 | 196.6 µs | 786.4 µs | 2.0 ms | 1.7 ms | C ≈ 0 | 0.03 ms | 92.0% |
| 996 | `_sanitize_text_fields` | user | 4.9 | 1.5 µs | 12.3 µs | 62.7 µs | 68.8 µs | 9.00 | 0.03 ms | 92.0% |
| 997 | `_wp_connectors_register_default_ai_providers` | user | 0.4 | 49.2 µs | 393.2 µs | 133.0 µs | 547.3 µs | 9.00 | 0.03 ms | 92.0% |
| 998 | `add_post_type_support` | user | 43.2 | 96 ns | 384 ns | 28.8 µs | 29.1 µs | 9.00 | 0.03 ms | 92.1% |
| 999 | `block_core_query_disable_enhanced_pagination` | user | — | 768 ns | — | 31.1 µs | — | 5.00 | 0.03 ms | 92.1% |
| 1000 | `determine_locale` | user | 6.7 | 12.3 µs | 98.3 µs | 1.8 ms | 6.1 ms | 5.00 | 0.03 ms | 92.1% |
| 1001 | `get_object_term_cache` | user | 8.3 | 3.1 µs | 12.3 µs | 95.5 µs | 362.7 µs | 9.00 | 0.03 ms | 92.1% |
| 1002 | `get_pages` | user | — | 196.6 µs | — | 1.3 ms | — | C ≈ 0 | 0.03 ms | 92.1% |
| 1003 | `get_taxonomies` | user | 4.3 | 1.5 µs | 12.3 µs | 37.9 µs | 99.5 µs | 9.00 | 0.03 ms | 92.1% |
| 1004 | `get_user_locale` | user | 7.5 | 12.3 µs | 49.2 µs | 1.8 ms | 6.1 ms | 5.00 | 0.03 ms | 92.1% |
| 1005 | `get_user_meta` | user | 18.5 | 6.1 µs | 24.6 µs | 484.6 µs | 1.2 ms | 9.00 | 0.03 ms | 92.2% |
| 1006 | `is_utf8_charset` | user | 15.4 | 384 ns | 1.5 µs | 56.8 µs | 264.4 µs | C ≈ 0 | 0.03 ms | 92.2% |
| 1007 | `parse_blocks` | user | 7.1 | 12.3 µs | 98.3 µs | 290.5 µs | 774.9 µs | C ≈ 0 | 0.03 ms | 92.2% |
| 1008 | `rest_preload_api_request` | user | 1.0 | 1.6 ms | 6.3 ms | 24.1 ms | 94.5 ms | C ≈ 0 | 0.03 ms | 92.2% |
| 1009 | `sanitize_post_field` | user | 57.0 | 48 ns | 1.5 µs | 156.6 µs | 312.4 µs | 3.67 | 0.03 ms | 92.2% |
| 1010 | `strval` | built-in | 2.8 | 96 ns | 192 ns | 22.5 µs | 13.9 µs | 5.00 | 0.03 ms | 92.2% |
| 1011 | `update_meta_cache` | user | 1.8 | 12.3 µs | 196.6 µs | 766.6 µs | 1.1 ms | 2.14 | 0.03 ms | 92.2% |
| 1012 | `wfGetUrlUtils` | user | — | 3.1 µs | — | 30.0 µs | — | C ≈ 0 | 0.03 ms | 92.3% |
| 1013 | `wp_array_slice_assoc` | user | 4.0 | 1.5 µs | 6.1 µs | 27.1 µs | 35.1 µs | 9.00 | 0.03 ms | 92.3% |
| 1014 | `wp_default_packages_inline_scripts` | user | 0.4 | 196.6 µs | 786.4 µs | 301.9 µs | 1.8 ms | C ≈ 0 | 0.03 ms | 92.3% |
| 1015 | `wp_json_file_decode` | user | 8.8 | 24.6 µs | 98.3 µs | 469.4 µs | 423.2 µs | 5.00 | 0.03 ms | 92.3% |
| 1016 | `wp_register_dimensions_support` | user | 41.8 | 48 ns | 192 ns | 20.8 µs | 23.3 µs | 5.00 | 0.03 ms | 92.3% |
| 1017 | `wp_timezone` | user | 11.4 | 12.3 µs | 98.3 µs | 89.7 µs | 366.4 µs | 9.00 | 0.03 ms | 92.3% |
| 1018 | `wp_validate_auth_cookie` | user | 0.6 | 786.4 µs | 1.6 ms | 1.3 ms | 4.1 ms | 9.00 | 0.03 ms | 92.3% |
| 1019 | `wpdb::get_results` | user | 4.4 | 196.6 µs | 393.2 µs | 9.2 ms | 3.2 ms | 5.00 | 0.03 ms | 92.4% |
| 1020 | `{closure} Setup.php:450` | user | — | — | — | — | — | C ≈ 0 | 0.03 ms | 92.4% |
| 1021 | `ComposerAutoloaderInit_mediawiki_vendor::getLoader` | user | 0.1 | 98.3 µs | 393.2 µs | 153.1 µs | 498.6 µs | 8.00 | 0.03 ms | 92.4% |
| 1022 | `Composer\Semver\VersionParser::parseConstraint` | user | 0.5 | 12.3 µs | 49.2 µs | 54.7 µs | 125.2 µs | C ≈ 0 | 0.03 ms | 92.4% |
| 1023 | `MediaWiki\Cache\LinkCache::getGoodLinkRow` | user | 0.2 | 393.2 µs | 786.4 µs | 1.5 ms | 3.4 ms | 4.50 | 0.03 ms | 92.4% |
| 1024 | `MediaWiki\Context\DerivativeContext::getLanguage` | user | 0.0 | 768 ns | 786.4 µs | 194.8 µs | 1.4 ms | 2.40 | 0.03 ms | 92.4% |
| 1025 | `MediaWiki\HookContainer\HookRunner::onParserBeforeInternalParse` | user | — | 1.5 µs | — | 35.8 µs | — | 8.00 | 0.03 ms | 92.4% |
| 1026 | `MediaWiki\MediaWikiEntryPoint::__construct` | user | 0.2 | 6.1 µs | 24.6 µs | 17.6 µs | 63.9 µs | C ≈ 0 | 0.03 ms | 92.4% |
| 1027 | `MediaWiki\OutputTransform\Stages\HardenNFC::transformText` | user | — | 1.5 µs | — | 25.0 µs | — | C ≈ 0 | 0.03 ms | 92.5% |
| 1028 | `MediaWiki\Parser\MagicWord::getRegex` | user | — | 1.5 µs | — | 37.5 µs | — | C ≈ 0 | 0.03 ms | 92.5% |
| 1029 | `MediaWiki\Parser\Parser::handleExternalLinks` | user | — | 3.1 µs | — | 595.6 µs | — | 3.33 | 0.03 ms | 92.5% |
| 1030 | `MediaWiki\Parser\ParserOutput::getOutputFlag` | user | — | 384 ns | — | 189.3 µs | — | 8.00 | 0.03 ms | 92.5% |
| 1031 | `MediaWiki\Parser\ParserOutput::setExtensionData` | user | — | 768 ns | — | 5.0 µs | — | C ≈ 0 | 0.03 ms | 92.5% |
| 1032 | `MediaWiki\Parser\Sanitizer::decodeCharReferencesAndNormalize` | user | 0.5 | 3.1 µs | 6.1 µs | 17.5 µs | 56.0 µs | C ≈ 0 | 0.03 ms | 92.5% |
| 1033 | `MediaWiki\Parser\StripState::unstripType` | user | — | 384 ns | — | 21.6 µs | — | 4.50 | 0.03 ms | 92.5% |
| 1034 | `MediaWiki\Permissions\PermissionManager::getUserPermissions` | user | 0.0 | 6.1 µs | 786.4 µs | 240.2 µs | 1.0 ms | C ≈ 0 | 0.03 ms | 92.5% |
| 1035 | `MediaWiki\ResourceLoader\ClientHtml::getData` | user | — | 768 ns | — | 208.2 µs | — | C ≈ 0 | 0.03 ms | 92.6% |
| 1036 | `MediaWiki\ResourceLoader\FileModule::getLanguageScripts` | user | 17.5 | 384 ns | 3.1 µs | 20.1 µs | 55.5 µs | C ≈ 0 | 0.03 ms | 92.6% |
| 1037 | `MediaWiki\ResourceLoader\ResourceLoader::isValidModuleName` | user | 10.3 | 384 ns | 1.5 µs | 21.0 µs | 26.0 µs | C ≈ 0 | 0.03 ms | 92.6% |
| 1038 | `MediaWiki\Settings\Config\ConfigSchemaAggregator::initMergeStrategies` | user | 0.1 | 196.6 µs | 786.4 µs | 427.5 µs | 928.2 µs | 2.75 | 0.03 ms | 92.6% |
| 1039 | `MediaWiki\Skin\SkinComponentFooter::getSiteFooterLinks` | user | — | 786.4 µs | — | 1.5 ms | — | C ≈ 0 | 0.03 ms | 92.6% |
| 1040 | `MediaWiki\SpecialPage\SpecialPage::getContext` | user | — | 192 ns | — | 19.8 µs | — | C ≈ 0 | 0.03 ms | 92.6% |
| 1041 | `MediaWiki\Tidy\RemexCompatFormatter::__construct` | user | — | 3.1 µs | — | 37.4 µs | — | 1.58 | 0.03 ms | 92.6% |
| 1042 | `MediaWiki\Title\NamespaceInfo::getCanonicalNamespaces` | user | 0.4 | 192 ns | 1.5 µs | 38.2 µs | 123.6 µs | 4.50 | 0.03 ms | 92.6% |
| 1043 | `MediaWiki\Title\Title::getPrefixedDBkey` | user | 0.1 | 3.1 µs | 49.2 µs | 754.6 µs | 117.5 µs | 4.50 | 0.03 ms | 92.6% |
| 1044 | `MediaWiki\Title\Title::normalizeFragment` | user | 0.6 | 1.5 µs | 3.1 µs | 22.5 µs | 32.2 µs | C ≈ 0 | 0.03 ms | 92.7% |
| 1045 | `MediaWiki\User\User::getName` | user | 0.6 | 768 ns | 6.1 µs | 239.4 µs | 157.5 µs | 4.50 | 0.03 ms | 92.7% |
| 1046 | `MessageCache::loadCachedMessagePageEntry` | user | 0.0 | 786.4 µs | 3.1 ms | 2.4 ms | 8.5 ms | 8.00 | 0.03 ms | 92.7% |
| 1047 | `SkinMustache::getTemplateData` | user | — | 100.7 ms | — | 105.3 ms | — | 2.40 | 0.03 ms | 92.7% |
| 1048 | `SplFileInfo::__toString` | built-in | 29.7 | 24 ns | 768 ns | 17.9 µs | 25.4 µs | C ≈ 0 | 0.03 ms | 92.7% |
| 1049 | `Symfony\Component\Yaml\Parser::preg_match` | user | — | 768 ns | — | 15.0 µs | — | C ≈ 0 | 0.03 ms | 92.7% |
| 1050 | `WP_Admin_Bar::_render_group` | user | 1.7 | 24.6 µs | 196.6 µs | 491.2 µs | 2.3 ms | 8.00 | 0.03 ms | 92.7% |
| 1051 | `WP_Block_Styles_Registry::register` | user | 5.6 | 384 ns | 1.5 µs | 21.2 µs | 75.1 µs | C ≈ 0 | 0.03 ms | 92.7% |
| 1052 | `WP_Comment_Query::parse_query` | user | 1.3 | 1.5 µs | 12.3 µs | 28.6 µs | 28.9 µs | C ≈ 0 | 0.03 ms | 92.8% |
| 1053 | `WP_Dependencies::do_items` | user | 1.2 | 393.2 µs | 1.6 ms | 21.9 ms | 121.8 ms | 1.58 | 0.03 ms | 92.8% |
| 1054 | `WP_Font_Face_Resolver::maybe_parse_name_from_comma_separated_list` | user | 8.4 | 768 ns | 6.1 µs | 26.1 µs | 44.3 µs | C ≈ 0 | 0.03 ms | 92.8% |
| 1055 | `WP_Paused_Extensions_Storage::get` | user | 16.7 | 1.5 µs | 12.3 µs | 43.6 µs | 69.8 µs | 8.00 | 0.03 ms | 92.8% |
| 1056 | `WP_Paused_Extensions_Storage::get_option_name` | user | 16.7 | 384 ns | 3.1 µs | 39.1 µs | 39.2 µs | C ≈ 0 | 0.03 ms | 92.8% |
| 1057 | `WP_Query::generate_postdata` | user | 2.3 | 6.1 µs | 49.2 µs | 146.8 µs | 213.5 µs | 8.00 | 0.03 ms | 92.8% |
| 1058 | `WP_Query::query` | user | 1.2 | 786.4 µs | 3.1 ms | 9.6 ms | 14.6 ms | 8.00 | 0.03 ms | 92.8% |
| 1059 | `WP_REST_Server::get_target_hints_for_link` | user | 0.3 | 786.4 µs | 3.1 ms | 1.6 ms | 8.1 ms | C ≈ 0 | 0.03 ms | 92.8% |
| 1060 | `WP_Script_Modules::get_import_map` | user | 0.5 | 49.2 µs | 393.2 µs | 291.5 µs | 725.3 µs | 2.75 | 0.03 ms | 92.9% |
| 1061 | `WP_Term::__construct` | user | 5.5 | 768 ns | 6.1 µs | 36.3 µs | 34.2 µs | 8.00 | 0.03 ms | 92.9% |
| 1062 | `WP_Theme_JSON_Resolver::get_block_data` | user | 0.5 | 3.1 µs | 393.2 µs | 528.1 µs | 1.1 ms | 1.88 | 0.03 ms | 92.9% |
| 1063 | `Wikimedia\Assert\Assert::hasType` | user | 3.6 | 768 ns | 3.1 µs | 33.9 µs | 56.7 µs | 8.00 | 0.03 ms | 92.9% |
| 1064 | `Wikimedia\DependencyStore\KeyValueDependencyStore::retrieveMulti` | user | 0.1 | 3.1 ms | 6.3 ms | 5.3 ms | 15.6 ms | 8.00 | 0.03 ms | 92.9% |
| 1065 | `Wikimedia\Rdbms\Database::assertHasConnectionHandle` | user | 27.7 | 768 ns | 1.5 µs | 48.1 µs | 56.4 µs | 2.40 | 0.03 ms | 92.9% |
| 1066 | `Wikimedia\Rdbms\Expression::__construct` | user | 0.6 | 6.1 µs | 12.3 µs | 26.1 µs | 59.6 µs | C ≈ 0 | 0.03 ms | 92.9% |
| 1067 | `Wikimedia\Rdbms\GeneralizedSql::__construct` | user | 27.4 | 96 ns | 192 ns | 11.7 µs | 40.9 µs | 8.00 | 0.03 ms | 92.9% |
| 1068 | `Wikimedia\Rdbms\MysqliResultWrapper::doFetchRow` | user | 25.3 | 3.1 µs | 12.3 µs | 136.9 µs | 139.6 µs | 2.17 | 0.03 ms | 93.0% |
| 1069 | `Wikimedia\Rdbms\Platform\SQLPlatform::fieldNameWithAlias` | user | 7.7 | 96 ns | 384 ns | 34.2 µs | 37.0 µs | 3.33 | 0.03 ms | 93.0% |
| 1070 | `Wikimedia\Rdbms\Replication\ReplicationReporter::getRecordedTransactionLagStatus` | user | 3.1 | 768 ns | 3.1 µs | 22.4 µs | 37.8 µs | 8.00 | 0.03 ms | 93.0% |
| 1071 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::emitDataRange` | user | — | 192 ns | — | 102.7 µs | — | 1.88 | 0.03 ms | 93.0% |
| 1072 | `Wikimedia\RemexHtml\TreeBuilder\BeforeHead::startTag` | user | — | 24.6 µs | — | 87.3 µs | — | C ≈ 0 | 0.03 ms | 93.0% |
| 1073 | `Wikimedia\RemexHtml\TreeBuilder\Dispatcher::switchMode` | user | — | 192 ns | — | 16.8 µs | — | 2.40 | 0.03 ms | 93.0% |
| 1074 | `Wikimedia\RemexHtml\TreeBuilder\InTable::characters` | user | — | 3.1 µs | — | 26.4 µs | — | C ≈ 0 | 0.03 ms | 93.0% |
| 1075 | `Wikimedia\Services\ServiceContainer::defineService` | user | 26.4 | 384 ns | 768 ns | 15.5 µs | 42.6 µs | 4.50 | 0.03 ms | 93.0% |
| 1076 | `Wikimedia\Stats\BufferingStatsdDataFactory::timing` | user | 1.5 | 384 ns | 768 ns | 30.8 µs | 145.8 µs | 8.00 | 0.03 ms | 93.0% |
| 1077 | `Wikimedia\Stats\StatsCache::clear` | user | 0.1 | 49.2 µs | 24.6 µs | 64.9 µs | 139.1 µs | C ≈ 0 | 0.03 ms | 93.1% |
| 1078 | `_post_type_meta_capabilities` | user | 10.8 | 384 ns | 1.5 µs | 25.2 µs | 32.7 µs | 8.00 | 0.03 ms | 93.1% |
| 1079 | `_wp_add_block_level_preset_styles` | user | — | 768 ns | — | 30.5 µs | — | 8.00 | 0.03 ms | 93.1% |
| 1080 | `array_push` | built-in | 50.4 | 48 ns | 384 ns | 41.0 µs | 44.4 µs | 3.33 | 0.03 ms | 93.1% |
| 1081 | `array_shift` | built-in | 2.3 | 192 ns | 192 ns | 14.8 µs | 18.1 µs | 8.00 | 0.03 ms | 93.1% |
| 1082 | `get_block_bindings_supported_attributes` | user | 4.6 | 768 ns | 1.5 µs | 38.1 µs | 33.7 µs | C ≈ 0 | 0.03 ms | 93.1% |
| 1083 | `get_post_types` | user | 3.8 | 6.1 µs | 24.6 µs | 55.1 µs | 134.6 µs | 8.00 | 0.03 ms | 93.1% |
| 1084 | `get_template_directory` | user | 57.0 | 3.1 µs | 24.6 µs | 60.8 µs | 388.9 µs | 8.00 | 0.03 ms | 93.1% |
| 1085 | `get_user_option` | user | 3.4 | 24.6 µs | 98.3 µs | 154.0 µs | 481.9 µs | C ≈ 0 | 0.03 ms | 93.2% |
| 1086 | `load_script_textdomain` | user | 4.5 | 49.2 µs | 196.6 µs | 292.4 µs | 878.7 µs | 8.00 | 0.03 ms | 93.2% |
| 1087 | `mysqli_free_result` | built-in | 10.6 | 768 ns | 1.5 µs | 34.3 µs | 27.3 µs | 1.78 | 0.03 ms | 93.2% |
| 1088 | `printf` | built-in | 6.2 | 384 ns | 1.5 µs | 94.1 µs | 133.6 µs | C ≈ 0 | 0.03 ms | 93.2% |
| 1089 | `register_widget` | user | 6.5 | 6.1 µs | 49.2 µs | 172.9 µs | 957.9 µs | C ≈ 0 | 0.03 ms | 93.2% |
| 1090 | `render_block_core_post_date` | user | — | 196.6 µs | — | 690.6 µs | — | C ≈ 0 | 0.03 ms | 93.2% |
| 1091 | `serialize_block_attributes` | user | 16.0 | 768 ns | 3.1 µs | 29.5 µs | 64.9 µs | 8.00 | 0.03 ms | 93.2% |
| 1092 | `sha1` | built-in | 0.1 | 1.5 µs | 3.1 µs | 24.1 µs | 6.9 µs | C ≈ 0 | 0.03 ms | 93.2% |
| 1093 | `spl_autoload_register` | built-in | 1.1 | 768 ns | 12.3 µs | 14.7 µs | 44.2 µs | C ≈ 0 | 0.03 ms | 93.3% |
| 1094 | `update_post_cache` | user | 0.9 | 3.1 µs | 49.2 µs | 194.8 µs | 2.8 ms | 8.00 | 0.03 ms | 93.3% |
| 1095 | `wfArrayToCgi` | user | 0.0 | 3.1 µs | 12.3 µs | 153.9 µs | 53.6 µs | 4.50 | 0.03 ms | 93.3% |
| 1096 | `wp_apply_border_support` | user | — | 3.1 µs | — | 82.2 µs | — | 3.33 | 0.03 ms | 93.3% |
| 1097 | `wp_cache_set_salted` | user | 3.2 | 3.1 µs | 12.3 µs | 29.4 µs | 64.4 µs | 3.33 | 0.03 ms | 93.3% |
| 1098 | `wp_get_scheduled_event` | user | 3.5 | 12.3 µs | 98.3 µs | 74.0 µs | 313.2 µs | 4.50 | 0.03 ms | 93.3% |
| 1099 | `wp_has_noncharacters` | user | 40.1 | 384 ns | 3.1 µs | 35.0 µs | 43.4 µs | 8.00 | 0.03 ms | 93.3% |
| 1100 | `wp_prime_option_caches` | user | 1.0 | 196.6 µs | 393.2 µs | 868.3 µs | 1.4 ms | C ≈ 0 | 0.03 ms | 93.3% |
| 1101 | `wp_print_inline_script_tag` | user | 2.8 | 49.2 µs | 196.6 µs | 213.6 µs | 746.6 µs | C ≈ 0 | 0.03 ms | 93.4% |
| 1102 | `wp_print_media_templates` | user | 0.1 | 786.4 µs | 3.1 ms | 1.2 ms | 4.4 ms | 8.00 | 0.03 ms | 93.4% |
| 1103 | `wp_register_custom_css_support` | user | 41.8 | 48 ns | 192 ns | 26.2 µs | 24.9 µs | 4.50 | 0.03 ms | 93.4% |
| 1104 | `{closure} ClassLoader.php:427` | user | — | — | — | — | — | C ≈ 0 | 0.03 ms | 93.4% |
| 1105 | `{closure} Runtime.php:413` | user | — | — | — | — | — | C ≈ 0 | 0.03 ms | 93.4% |
| 1106 | `{closure} class-wp-block-supports.php:250` | user | — | — | — | — | — | C ≈ 0 | 0.03 ms | 93.4% |
| 1107 | `ArrayIterator::valid` | built-in | — | 96 ns | — | 316 ns | — | 7.00 | 0.02 ms | 93.4% |
| 1108 | `CLDRPluralRuleParser\Evaluator::evaluateCompiled` | user | — | 24.6 µs | — | 70.5 µs | — | C ≈ 0 | 0.02 ms | 93.4% |
| 1109 | `FilterIterator::rewind` | built-in | 0.8 | 24.6 µs | 49.2 µs | 80.1 µs | 188.8 µs | 2.50 | 0.02 ms | 93.4% |
| 1110 | `MediaWiki\Auth\AbstractAuthenticationProvider::init` | user | — | 6.1 µs | — | 47.2 µs | — | C ≈ 0 | 0.02 ms | 93.5% |
| 1111 | `MediaWiki\Context\RequestContext::fetchSkinName` | user | — | 49.2 µs | — | 149.0 µs | — | C ≈ 0 | 0.02 ms | 93.5% |
| 1112 | `MediaWiki\HookContainer\HookRunner::onGetLocalURL__Internal` | user | 0.1 | 768 ns | 6.1 µs | 19.0 µs | 10.9 µs | 4.00 | 0.02 ms | 93.5% |
| 1113 | `MediaWiki\HookContainer\HookRunner::onLinkerMakeExternalLink` | user | — | 1.5 µs | — | 9.0 µs | — | C ≈ 0 | 0.02 ms | 93.5% |
| 1114 | `MediaWiki\Html\Html::element` | user | — | 6.1 µs | — | 87.6 µs | — | 7.00 | 0.02 ms | 93.5% |
| 1115 | `MediaWiki\Logger\LoggerFactory::getInstance` | user | 5.5 | 1.5 µs | 6.1 µs | 103.5 µs | 563.7 µs | 4.00 | 0.02 ms | 93.5% |
| 1116 | `MediaWiki\OutputTransform\OutputTransformStage::__construct` | user | — | 768 ns | — | 2.0 µs | — | 4.00 | 0.02 ms | 93.5% |
| 1117 | `MediaWiki\Output\OutputPage::sendCacheControl` | user | — | 98.3 µs | — | 145.2 µs | — | C ≈ 0 | 0.02 ms | 93.5% |
| 1118 | `MediaWiki\Page\PageStore::getPageByReference` | user | 0.2 | 786.4 µs | 1.6 ms | 1.6 ms | 6.2 ms | 4.00 | 0.02 ms | 93.5% |
| 1119 | `MediaWiki\Page\PageStoreRecord::__construct` | user | 0.2 | 12.3 µs | 49.2 µs | 49.0 µs | 122.1 µs | C ≈ 0 | 0.02 ms | 93.6% |
| 1120 | `MediaWiki\Parser\MagicWordArray::matchStartAndRemove` | user | — | 6.1 µs | — | 62.7 µs | — | C ≈ 0 | 0.02 ms | 93.6% |
| 1121 | `MediaWiki\Parser\PPDStack_Hash::pop` | user | — | 1.5 µs | — | 18.7 µs | — | C ≈ 0 | 0.02 ms | 93.6% |
| 1122 | `MediaWiki\Parser\Parser::__construct` | user | — | 786.4 µs | — | 1.6 ms | — | 7.00 | 0.02 ms | 93.6% |
| 1123 | `MediaWiki\Parser\Parser::formatPageTitle` | user | — | 3.1 µs | — | 53.5 µs | — | 4.00 | 0.02 ms | 93.6% |
| 1124 | `MediaWiki\Parser\Parser::getTargetLanguage` | user | — | 3.1 µs | — | 40.5 µs | — | 2.20 | 0.02 ms | 93.6% |
| 1125 | `MediaWiki\Parser\ParserFactory::create` | user | — | 786.4 µs | — | 1.7 ms | — | C ≈ 0 | 0.02 ms | 93.6% |
| 1126 | `MediaWiki\Parser\ParserOutput::getRawText` | user | — | 96 ns | — | 10.2 µs | — | C ≈ 0 | 0.02 ms | 93.6% |
| 1127 | `MediaWiki\Parser\ParserOutput::recordTimeProfile` | user | — | 6.1 µs | — | 41.5 µs | — | 7.00 | 0.02 ms | 93.6% |
| 1128 | `MediaWiki\Parser\ParserOutput::setContentHolderText` | user | — | 384 ns | — | 26.6 µs | — | 2.50 | 0.02 ms | 93.6% |
| 1129 | `MediaWiki\Parser\ParserOutput::setTitleText` | user | — | 1.5 µs | — | 86.4 µs | — | C ≈ 0 | 0.02 ms | 93.7% |
| 1130 | `MediaWiki\Registration\ExtensionProcessor::extractConfig2` | user | 0.5 | 12.3 µs | 49.2 µs | 43.6 µs | 158.9 µs | 4.00 | 0.02 ms | 93.7% |
| 1131 | `MediaWiki\ResourceLoader\MessageBlobStore::generateMessageBlob` | user | 2.8 | 1.6 ms | 3.1 ms | 40.9 ms | 133.7 ms | 2.50 | 0.02 ms | 93.7% |
| 1132 | `MediaWiki\ResourceLoader\Module::expandRelativePaths` | user | 10.3 | 384 ns | 3.1 µs | 5.2 µs | 37.7 µs | 7.00 | 0.02 ms | 93.7% |
| 1133 | `MediaWiki\ResourceLoader\OOUIImageModule::loadFromDefinition` | user | 4.6 | 96 ns | 384 ns | 3.5 ms | 8.4 ms | 7.00 | 0.02 ms | 93.7% |
| 1134 | `MediaWiki\ResourceLoader\OOUIImageModule::readJSONFile` | user | 2.8 | 49.2 µs | 98.3 µs | 202.8 µs | 716.5 µs | C ≈ 0 | 0.02 ms | 93.7% |
| 1135 | `MediaWiki\ResourceLoader\SiteStylesModule::getPages` | user | 0.2 | 12.3 µs | 12.3 µs | 29.5 µs | 53.9 µs | C ≈ 0 | 0.02 ms | 93.7% |
| 1136 | `MediaWiki\ResourceLoader\SkinModule::__construct` | user | 0.4 | 24.6 µs | 98.3 µs | 59.6 µs | 221.5 µs | C ≈ 0 | 0.02 ms | 93.7% |
| 1137 | `MediaWiki\Revision\RevisionStoreFactory::getStore` | user | 0.1 | 49.2 µs | 393.2 µs | 98.4 µs | 785.6 µs | C ≈ 0 | 0.02 ms | 93.7% |
| 1138 | `MediaWiki\Settings\Config\GlobalConfigBuilder::update` | user | 2.6 | 384 ns | 1.5 µs | 1.7 µs | 22.6 µs | C ≈ 0 | 0.02 ms | 93.7% |
| 1139 | `MediaWiki\Settings\SettingsBuilder::getInstance` | user | 0.1 | 49.2 µs | 393.2 µs | 123.5 µs | 539.3 µs | C ≈ 0 | 0.02 ms | 93.8% |
| 1140 | `MediaWiki\Skin\SkinComponentSearch::getTemplateData` | user | — | 1.6 ms | — | 3.6 ms | — | C ≈ 0 | 0.02 ms | 93.8% |
| 1141 | `MediaWiki\SpecialPage\SpecialPage::including` | user | — | 768 ns | — | 3.4 µs | — | 7.00 | 0.02 ms | 93.8% |
| 1142 | `MediaWiki\SpecialPage\SpecialPageFactory::getPageList` | user | 0.0 | 768 ns | 49.2 µs | 34.8 µs | 98.3 µs | 7.00 | 0.02 ms | 93.8% |
| 1143 | `MediaWiki\Specials\SpecialVersion::getClientSideLibraries` | user | — | 12.6 ms | — | 15.7 ms | — | C ≈ 0 | 0.02 ms | 93.8% |
| 1144 | `MediaWiki\Title\NamespaceInfo::hasSubpages` | user | — | 768 ns | — | 13.9 µs | — | C ≈ 0 | 0.02 ms | 93.8% |
| 1145 | `MediaWiki\Title\Title::exists` | user | 0.1 | 6.1 µs | 12.3 µs | 174.1 µs | 41.1 µs | 7.00 | 0.02 ms | 93.8% |
| 1146 | `MediaWiki\Title\Title::getInterwiki` | user | 1.4 | 96 ns | 192 ns | 22.1 µs | 2.0 µs | 4.00 | 0.02 ms | 93.8% |
| 1147 | `MediaWiki\Title\Title::getPageLanguage` | user | — | 12.3 µs | — | 210.7 µs | — | 7.00 | 0.02 ms | 93.8% |
| 1148 | `MediaWiki\Title\TitleValue::getText` | user | 0.8 | 768 ns | 3.1 µs | 25.0 µs | 30.4 µs | 7.00 | 0.02 ms | 93.9% |
| 1149 | `MediaWiki\Title\TitleValue::tryNew` | user | 0.2 | 6.1 µs | 24.6 µs | 102.9 µs | 119.0 µs | C ≈ 0 | 0.02 ms | 93.9% |
| 1150 | `Symfony\Component\Yaml\Parser::getNextEmbedBlock` | user | — | 12.3 µs | — | 86.5 µs | — | 4.00 | 0.02 ms | 93.9% |
| 1151 | `WP_Block_List::offsetGet` | user | — | 3.1 µs | — | 66.4 µs | — | 7.00 | 0.02 ms | 93.9% |
| 1152 | `WP_Block_Patterns_Registry::register` | user | 39.2 | 768 ns | 6.1 µs | 52.9 µs | 48.0 µs | 3.00 | 0.02 ms | 93.9% |
| 1153 | `WP_Block_Type::__isset` | user | 9.3 | 96 ns | 384 ns | 28.9 µs | 15.1 µs | 7.00 | 0.02 ms | 93.9% |
| 1154 | `WP_Connector_Registry::register` | user | 1.4 | 1.5 µs | 12.3 µs | 22.1 µs | 74.4 µs | C ≈ 0 | 0.02 ms | 93.9% |
| 1155 | `WP_Dependencies::do_item` | user | 42.0 | 96 ns | 384 ns | 22.8 µs | 23.8 µs | C ≈ 0 | 0.02 ms | 93.9% |
| 1156 | `WP_Font_Face::compile_src` | user | 54.3 | 192 ns | 1.5 µs | 26.4 µs | 34.3 µs | 7.00 | 0.02 ms | 93.9% |
| 1157 | `WP_Font_Face_Resolver::parse_settings` | user | 0.6 | 196.6 µs | 786.4 µs | 6.9 ms | 81.6 ms | C ≈ 0 | 0.02 ms | 93.9% |
| 1158 | `WP_HTML_Decoder::decode` | user | 12.4 | 192 ns | 1.5 µs | 27.8 µs | 52.9 µs | 7.00 | 0.02 ms | 94.0% |
| 1159 | `WP_Icon_Collections_Registry::get_instance` | user | 32.0 | 48 ns | 192 ns | 22.7 µs | 24.9 µs | 7.00 | 0.02 ms | 94.0% |
| 1160 | `WP_Locale::is_rtl` | user | 20.5 | 48 ns | 192 ns | 11.9 µs | 20.8 µs | C ≈ 0 | 0.02 ms | 94.0% |
| 1161 | `WP_Screen::render_screen_meta` | user | 0.2 | 196.6 µs | 786.4 µs | 413.0 µs | 2.0 ms | 4.00 | 0.02 ms | 94.0% |
| 1162 | `WP_Style_Engine::get_css_declarations` | user | — | 768 ns | — | 48.0 µs | — | C ≈ 0 | 0.02 ms | 94.0% |
| 1163 | `WP_Style_Engine_CSS_Rule::add_declarations` | user | — | 1.5 µs | — | 35.4 µs | — | 7.00 | 0.02 ms | 94.0% |
| 1164 | `WP_Tax_Query::__construct` | user | 2.2 | 1.5 µs | 12.3 µs | 23.6 µs | 66.8 µs | C ≈ 0 | 0.02 ms | 94.0% |
| 1165 | `WP_Tax_Query::sanitize_query` | user | 2.2 | 384 ns | 6.1 µs | 17.2 µs | 50.5 µs | C ≈ 0 | 0.02 ms | 94.0% |
| 1166 | `WP_Term::get_instance` | user | 5.5 | 6.1 µs | 49.2 µs | 47.5 µs | 159.4 µs | 4.00 | 0.02 ms | 94.0% |
| 1167 | `WP_Term_Query::generate_cache_key` | user | 1.2 | 12.3 µs | 24.6 µs | 73.8 µs | 119.1 µs | C ≈ 0 | 0.02 ms | 94.1% |
| 1168 | `WP_Term_Query::populate_terms` | user | 1.0 | 12.3 µs | 98.3 µs | 205.0 µs | 2.0 ms | C ≈ 0 | 0.02 ms | 94.1% |
| 1169 | `WP_Textdomain_Registry::get_language_files_from_path` | user | 2.4 | 6.1 µs | 24.6 µs | 85.0 µs | 103.9 µs | 7.00 | 0.02 ms | 94.1% |
| 1170 | `WP_Theme::get` | user | 14.3 | 1.5 µs | 12.3 µs | 216.8 µs | 295.2 µs | 2.00 | 0.02 ms | 94.1% |
| 1171 | `WP_Theme_JSON_Data::__construct` | user | 1.2 | 196.6 µs | 1.6 ms | 2.7 ms | 10.4 ms | C ≈ 0 | 0.02 ms | 94.1% |
| 1172 | `WP_Theme_JSON_Schema::migrate` | user | 13.7 | 192 ns | 768 ns | 22.5 µs | 28.6 µs | 7.00 | 0.02 ms | 94.1% |
| 1173 | `WP_User::__get` | user | 15.7 | 3.1 µs | 24.6 µs | 96.5 µs | 435.5 µs | 2.00 | 0.02 ms | 94.1% |
| 1174 | `Wikimedia\Assert\Assert::parameterElementType` | user | 0.1 | 3.1 µs | 24.6 µs | 17.6 µs | 23.7 µs | C ≈ 0 | 0.02 ms | 94.1% |
| 1175 | `Wikimedia\IPUtils::isValidIPv4` | user | 0.6 | 768 ns | 3.1 µs | 188.8 µs | 29.4 µs | 4.00 | 0.02 ms | 94.1% |
| 1176 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::doGetMulti` | user | 0.8 | 768 ns | 3.1 µs | 52.9 µs | 181.8 µs | C ≈ 0 | 0.02 ms | 94.1% |
| 1177 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::trackDuplicateKeys` | user | 44.3 | 96 ns | 192 ns | 9.8 µs | 36.2 µs | C ≈ 0 | 0.02 ms | 94.2% |
| 1178 | `Wikimedia\Rdbms\DBConnRef::selectRow` | user | 0.2 | 393.2 µs | 786.4 µs | 3.2 ms | 2.6 ms | C ≈ 0 | 0.02 ms | 94.2% |
| 1179 | `Wikimedia\Rdbms\Expression::toSql` | user | 0.7 | 3.1 µs | 12.3 µs | 40.2 µs | 71.3 µs | C ≈ 0 | 0.02 ms | 94.2% |
| 1180 | `Wikimedia\Rdbms\LoadBalancer::finalizePrimaryChanges` | user | 0.6 | 12.3 µs | 49.2 µs | 52.2 µs | 183.5 µs | C ≈ 0 | 0.02 ms | 94.2% |
| 1181 | `Wikimedia\Rdbms\LoadBalancer::isPrimaryRunningReadOnly` | user | 0.2 | 24.6 µs | 786.4 µs | 904.0 µs | 3.7 ms | C ≈ 0 | 0.02 ms | 94.2% |
| 1182 | `Wikimedia\Rdbms\Platform\SQLPlatform::timestamp` | user | 0.6 | 24.6 µs | 98.3 µs | 119.2 µs | 347.8 µs | C ≈ 0 | 0.02 ms | 94.2% |
| 1183 | `Wikimedia\Rdbms\Query::getWriteTable` | user | 27.5 | 96 ns | 192 ns | 17.7 µs | 24.8 µs | 4.00 | 0.02 ms | 94.2% |
| 1184 | `Wikimedia\Rdbms\TransactionManager::onCommit` | user | 2.0 | 384 ns | 3.1 µs | 16.8 µs | 27.5 µs | 7.00 | 0.02 ms | 94.2% |
| 1185 | `Wikimedia\Rdbms\TransactionProfiler::setExpectation` | user | 0.9 | 192 ns | 768 ns | 12.3 µs | 8.0 µs | C ≈ 0 | 0.02 ms | 94.2% |
| 1186 | `Wikimedia\RemexHtml\TreeBuilder\Initial::startTag` | user | — | 49.2 µs | — | 260.1 µs | — | C ≈ 0 | 0.02 ms | 94.3% |
| 1187 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::adoptionAgency` | user | — | 12.3 µs | — | 94.0 µs | — | 4.00 | 0.02 ms | 94.3% |
| 1188 | `Wikimedia\Stats\Metrics\CounterMetric::setLabel` | user | 7.8 | 6.1 µs | 12.3 µs | 34.3 µs | 105.6 µs | 2.50 | 0.02 ms | 94.3% |
| 1189 | `_get_block_templates_files` | user | 0.4 | 393.2 µs | 786.4 µs | 13.3 ms | 24.4 ms | 7.00 | 0.02 ms | 94.3% |
| 1190 | `_get_meta_table` | user | 3.0 | 768 ns | 3.1 µs | 18.2 µs | 43.3 µs | C ≈ 0 | 0.02 ms | 94.3% |
| 1191 | `_inject_theme_attribute_in_template_part_block` | user | 23.6 | 96 ns | 384 ns | 37.2 µs | 139.4 µs | 4.00 | 0.02 ms | 94.3% |
| 1192 | `_is_utf8_charset` | user | 15.4 | 192 ns | 768 ns | 24.5 µs | 40.8 µs | 7.00 | 0.02 ms | 94.3% |
| 1193 | `array_intersect_key` | built-in | 83.6 | 192 ns | 384 ns | 36.2 µs | 25.6 µs | 2.00 | 0.02 ms | 94.3% |
| 1194 | `extension_loaded` | built-in | 14.5 | 384 ns | 768 ns | 34.5 µs | 76.4 µs | 7.00 | 0.02 ms | 94.3% |
| 1195 | `get_bloginfo` | user | 3.9 | 6.1 µs | 24.6 µs | 131.2 µs | 415.8 µs | 3.00 | 0.02 ms | 94.3% |
| 1196 | `get_blogs_of_user` | user | 0.8 | 24.6 µs | 98.3 µs | 101.9 µs | 275.1 µs | C ≈ 0 | 0.02 ms | 94.4% |
| 1197 | `get_locale` | user | 10.6 | 3.1 µs | 24.6 µs | 473.3 µs | 1.1 ms | C ≈ 0 | 0.02 ms | 94.4% |
| 1198 | `get_post_class` | user | 0.8 | 98.3 µs | 786.4 µs | 248.6 µs | 1.5 ms | 4.00 | 0.02 ms | 94.4% |
| 1199 | `get_user_by` | user | 9.0 | 12.3 µs | 49.2 µs | 1.1 ms | 2.7 ms | C ≈ 0 | 0.02 ms | 94.4% |
| 1200 | `is_feed` | user | 1.0 | 192 ns | 3.1 µs | 23.5 µs | 28.3 µs | C ≈ 0 | 0.02 ms | 94.4% |
| 1201 | `is_rtl` | user | 20.5 | 192 ns | 1.5 µs | 26.0 µs | 33.6 µs | 4.00 | 0.02 ms | 94.4% |
| 1202 | `number_format_i18n` | user | 4.6 | 1.5 µs | 6.1 µs | 36.0 µs | 109.9 µs | C ≈ 0 | 0.02 ms | 94.4% |
| 1203 | `redirect_canonical` | user | 0.1 | 49.2 µs | 393.2 µs | 219.2 µs | 1.1 ms | C ≈ 0 | 0.02 ms | 94.4% |
| 1204 | `remove_filter` | user | 18.0 | 1.5 µs | 6.1 µs | 27.6 µs | 55.5 µs | 1.86 | 0.02 ms | 94.4% |
| 1205 | `render_block_core_navigation_link` | user | — | 49.2 µs | — | 219.3 µs | — | 7.00 | 0.02 ms | 94.4% |
| 1206 | `rest_is_field_included` | user | 17.4 | 192 ns | 768 ns | 24.6 µs | 83.1 µs | C ≈ 0 | 0.02 ms | 94.5% |
| 1207 | `smilies_init` | user | 0.4 | 24.6 µs | 196.6 µs | 62.7 µs | 322.9 µs | C ≈ 0 | 0.02 ms | 94.5% |
| 1208 | `wp_add_parent_layout_to_parsed_block` | user | — | 384 ns | — | 23.4 µs | — | 7.00 | 0.02 ms | 94.5% |
| 1209 | `wp_cache_set` | user | 10.7 | 1.5 µs | 6.1 µs | 30.4 µs | 53.0 µs | 7.00 | 0.02 ms | 94.5% |
| 1210 | `wp_get_global_stylesheet` | user | 0.2 | 1.6 ms | 6.3 ms | 7.3 ms | 41.9 ms | C ≈ 0 | 0.02 ms | 94.5% |
| 1211 | `wp_register_alignment_support` | user | 41.8 | 384 ns | 1.5 µs | 25.6 µs | 65.6 µs | 2.20 | 0.02 ms | 94.5% |
| 1212 | `wp_register_anchor_support` | user | 41.8 | 192 ns | 1.5 µs | 38.4 µs | 51.2 µs | 4.00 | 0.02 ms | 94.5% |
| 1213 | `wp_register_block_style_variations_from_theme_json_partials` | user | 0.4 | 24.6 µs | 98.3 µs | 70.6 µs | 292.5 µs | C ≈ 0 | 0.02 ms | 94.5% |
| 1214 | `wpdb::get_row` | user | 4.0 | 196.6 µs | 393.2 µs | 736.5 µs | 1.1 ms | 4.00 | 0.02 ms | 94.5% |
| 1215 | `wpdb::set_prefix` | user | 0.4 | 24.6 µs | 98.3 µs | 86.6 µs | 501.4 µs | 7.00 | 0.02 ms | 94.6% |
| 1216 | `{closure} LinkCache.php:439` | user | — | — | — | — | — | 4.00 | 0.02 ms | 94.6% |
| 1217 | `DateTime::format` | built-in | 15.0 | 768 ns | 768 ns | 30.6 µs | 28.2 µs | 1.31 | 0.02 ms | 94.6% |
| 1218 | `LocalisationCache::mergeItem` | user | 4.3 | 48 ns | 384 ns | 306.6 µs | 28.6 µs | 3.50 | 0.02 ms | 94.6% |
| 1219 | `MWExceptionHandler::logError` | user | 0.5 | — | 98.3 µs | — | 637.9 µs | C ≈ 0 | 0.02 ms | 94.6% |
| 1220 | `MediaWiki\Api\ApiMain::__construct` | user | 0.0 | 196.6 µs | 1.6 ms | 536.4 µs | 1.8 ms | C ≈ 0 | 0.02 ms | 94.6% |
| 1221 | `MediaWiki\Cache\LinkBatch::addObj` | user | 0.3 | 6.1 µs | 12.3 µs | 36.2 µs | 58.7 µs | C ≈ 0 | 0.02 ms | 94.6% |
| 1222 | `MediaWiki\Context\ContextSource::getLanguage` | user | 0.0 | 768 ns | 786.4 µs | 196.3 µs | 1.4 ms | C ≈ 0 | 0.02 ms | 94.6% |
| 1223 | `MediaWiki\Context\DerivativeContext::__construct` | user | 0.0 | 768 ns | 6.1 µs | 10.2 µs | 7.3 µs | C ≈ 0 | 0.02 ms | 94.6% |
| 1224 | `MediaWiki\Context\RequestContext::getMain` | user | 1.3 | 384 ns | 768 ns | 10.5 µs | 15.8 µs | 2.00 | 0.02 ms | 94.6% |
| 1225 | `MediaWiki\Context\RequestContext::getOutput` | user | 0.3 | 192 ns | 768 ns | 218.7 µs | 2.3 ms | C ≈ 0 | 0.02 ms | 94.6% |
| 1226 | `MediaWiki\Context\RequestContext::getRequest` | user | 6.7 | 96 ns | 192 ns | 27.9 µs | 54.4 µs | 2.67 | 0.02 ms | 94.7% |
| 1227 | `MediaWiki\Deferred\DeferredUpdatesScope::processUpdates` | user | 0.2 | 6.1 µs | 24.6 µs | 2.5 ms | 42.4 µs | C ≈ 0 | 0.02 ms | 94.7% |
| 1228 | `MediaWiki\HookContainer\HookContainer::normalizeHandler` | user | 0.2 | 12.3 µs | 24.6 µs | 337.7 µs | 1.9 ms | C ≈ 0 | 0.02 ms | 94.7% |
| 1229 | `MediaWiki\HookContainer\HookRunner::onParserClearState` | user | — | 1.5 µs | — | 43.2 µs | — | 2.67 | 0.02 ms | 94.7% |
| 1230 | `MediaWiki\Linker\Linker::tooltip` | user | — | 786.4 µs | — | 4.0 ms | — | C ≈ 0 | 0.02 ms | 94.7% |
| 1231 | `MediaWiki\Message\Message::inContentLanguage` | user | 0.2 | 6.1 µs | 24.6 µs | 24.0 µs | 58.4 µs | 6.00 | 0.02 ms | 94.7% |
| 1232 | `MediaWiki\Output\OutputPage::getBottomScripts` | user | — | 786.4 µs | — | 1.4 ms | — | C ≈ 0 | 0.02 ms | 94.7% |
| 1233 | `MediaWiki\Parser\BlockLevelPass::closeParagraph` | user | — | 768 ns | — | 12.2 µs | — | 6.00 | 0.02 ms | 94.7% |
| 1234 | `MediaWiki\Parser\LinkHolderArray::__construct` | user | — | 1.5 µs | — | 19.0 µs | — | 6.00 | 0.02 ms | 94.7% |
| 1235 | `MediaWiki\Parser\MagicWordArray::getBaseRegex` | user | — | 384 ns | — | 117.1 µs | — | C ≈ 0 | 0.02 ms | 94.7% |
| 1236 | `MediaWiki\Parser\MagicWordArray::getHash` | user | — | 192 ns | — | 254.5 µs | — | 6.00 | 0.02 ms | 94.7% |
| 1237 | `MediaWiki\Parser\PPNode_Hash_Text::__construct` | user | — | 768 ns | — | 6.0 µs | — | C ≈ 0 | 0.02 ms | 94.7% |
| 1238 | `MediaWiki\Parser\ParserOutput::getDisplayTitle` | user | — | 768 ns | — | 15.8 µs | — | C ≈ 0 | 0.02 ms | 94.8% |
| 1239 | `MediaWiki\Parser\ParserOutput::getWrapperDivClass` | user | — | 768 ns | — | 24.5 µs | — | 2.00 | 0.02 ms | 94.8% |
| 1240 | `MediaWiki\Parser\Sanitizer::validateAttributes` | user | — | 12.3 µs | — | 56.5 µs | — | C ≈ 0 | 0.02 ms | 94.8% |
| 1241 | `MediaWiki\Request\WebRequest::getCookie` | user | 1.3 | 768 ns | 1.5 µs | 25.4 µs | 33.6 µs | C ≈ 0 | 0.02 ms | 94.8% |
| 1242 | `MediaWiki\Request\WebRequest::getGPCVal` | user | 3.9 | 384 ns | 768 ns | 10.0 µs | 38.3 µs | C ≈ 0 | 0.02 ms | 94.8% |
| 1243 | `MediaWiki\Request\WebRequest::getGlobalRequestURL` | user | 0.6 | 6.1 µs | 12.3 µs | 14.6 µs | 117.8 µs | C ≈ 0 | 0.02 ms | 94.8% |
| 1244 | `MediaWiki\Request\WebRequest::getServerInfo` | user | 1.4 | 384 ns | 1.5 µs | 2.2 µs | 28.6 µs | 6.00 | 0.02 ms | 94.8% |
| 1245 | `MediaWiki\ResourceLoader\FileModule::expandPackageFiles` | user | 17.5 | 384 ns | 1.5 µs | 3.3 ms | 8.7 ms | 2.67 | 0.02 ms | 94.8% |
| 1246 | `MediaWiki\ResourceLoader\FileModule::extractBasePaths` | user | 20.1 | 3.1 µs | 12.3 µs | 33.8 µs | 192.3 µs | 2.25 | 0.02 ms | 94.8% |
| 1247 | `MediaWiki\ResourceLoader\FileModule::getGroup` | user | 17.5 | 96 ns | 192 ns | 5.4 µs | 3.6 µs | 6.00 | 0.02 ms | 94.8% |
| 1248 | `MediaWiki\ResourceLoader\FileModule::setSkinStylesOverride` | user | 8.8 | 1.5 µs | 3.1 µs | 55.5 µs | 222.3 µs | 1.71 | 0.02 ms | 94.8% |
| 1249 | `MediaWiki\ResourceLoader\ImageModule::getGlobalVariants` | user | 14.0 | 384 ns | 1.5 µs | 19.8 µs | 45.3 µs | C ≈ 0 | 0.02 ms | 94.9% |
| 1250 | `MediaWiki\ResourceLoader\ResourceLoader::makeHash` | user | 10.3 | 6.1 µs | 24.6 µs | 271.0 µs | 292.5 µs | 6.00 | 0.02 ms | 94.9% |
| 1251 | `MediaWiki\Session\SessionManager::__construct` | user | 0.1 | 1.6 ms | 6.3 ms | 2.5 ms | 8.6 ms | 6.00 | 0.02 ms | 94.9% |
| 1252 | `MediaWiki\Settings\Config\ConfigSchemaAggregator::setListValueInternal` | user | 13.4 | 48 ns | 192 ns | 13.3 µs | 21.5 µs | C ≈ 0 | 0.02 ms | 94.9% |
| 1253 | `MediaWiki\Settings\SettingsBuilder::applySchemas` | user | 0.2 | 3.1 µs | 6.1 µs | 407.8 µs | 1.6 ms | C ≈ 0 | 0.02 ms | 94.9% |
| 1254 | `MediaWiki\Skin\SkinComponentSearch::getSearchInputAttributes` | user | — | 786.4 µs | — | 1.6 ms | — | C ≈ 0 | 0.02 ms | 94.9% |
| 1255 | `MediaWiki\Skins\Vector\Components\VectorComponentSearchBox::getTemplateData` | user | — | 1.6 ms | — | 3.4 ms | — | C ≈ 0 | 0.02 ms | 94.9% |
| 1256 | `MediaWiki\Skins\Vector\Components\VectorComponentUserLinks::getTemplateData` | user | — | 3.1 ms | — | 3.8 ms | — | C ≈ 0 | 0.02 ms | 94.9% |
| 1257 | `MediaWiki\Skins\Vector\FeatureManagement\FeatureManager::registerRequirement` | user | — | 768 ns | — | 16.0 µs | — | C ≈ 0 | 0.02 ms | 94.9% |
| 1258 | `MediaWiki\Skins\Vector\Hooks::onSkinTemplateNavigation` | user | — | 98.3 µs | — | 141.4 µs | — | C ≈ 0 | 0.02 ms | 94.9% |
| 1259 | `MediaWiki\SpecialPage\SpecialPage::getTitleValueFor` | user | 0.0 | 12.3 µs | 3.1 ms | 1.2 ms | 2.8 ms | C ≈ 0 | 0.02 ms | 94.9% |
| 1260 | `MediaWiki\Title\Title::fixSpecialName` | user | — | 768 ns | — | 35.5 µs | — | C ≈ 0 | 0.02 ms | 94.9% |
| 1261 | `MediaWiki\Title\Title::getArticleID` | user | 0.6 | 1.5 µs | 3.1 µs | 1.9 ms | 7.0 ms | 3.50 | 0.02 ms | 95.0% |
| 1262 | `MediaWiki\User\Options\DefaultOptionsLookup::getDefaultOptions` | user | 0.1 | 1.5 µs | 393.2 µs | 153.2 µs | 936.3 µs | 3.50 | 0.02 ms | 95.0% |
| 1263 | `MediaWiki\User\Options\UserOptionsManager::getOptions` | user | — | 98.3 µs | — | 283.1 µs | — | 3.50 | 0.02 ms | 95.0% |
| 1264 | `MediaWiki\User\User::getWikiId` | user | 1.6 | 96 ns | 192 ns | 1.0 µs | 1.1 µs | 3.50 | 0.02 ms | 95.0% |
| 1265 | `MediaWiki\User\UserGroupManagerFactory::getUserGroupManager` | user | 0.1 | 24.6 µs | 98.3 µs | 44.5 µs | 121.5 µs | C ≈ 0 | 0.02 ms | 95.0% |
| 1266 | `MessageCache::getLanguageObject` | user | 31.1 | 96 ns | 192 ns | 50.5 µs | 27.4 µs | 6.00 | 0.02 ms | 95.0% |
| 1267 | `MessageCache::loadFromDBWithMainLock` | user | 0.1 | 3.1 ms | 6.3 ms | 13.2 ms | 18.1 ms | C ≈ 0 | 0.02 ms | 95.0% |
| 1268 | `OOUI\Tag::appendContent` | user | — | 1.5 µs | — | 31.0 µs | — | C ≈ 0 | 0.02 ms | 95.0% |
| 1269 | `OOUI\Tag::getGeneratedAttributes` | user | — | 768 ns | — | 16.3 µs | — | C ≈ 0 | 0.02 ms | 95.0% |
| 1270 | `ObjectCacheFactory::newFromId` | user | 0.4 | 12.3 µs | 49.2 µs | 101.6 µs | 453.8 µs | C ≈ 0 | 0.02 ms | 95.0% |
| 1271 | `SectionProfiler::getErrorEntry` | user | — | 768 ns | — | 41.2 µs | — | C ≈ 0 | 0.02 ms | 95.0% |
| 1272 | `Skin::doEditSectionLinksHTML` | user | — | 49.2 µs | — | 1.0 ms | — | C ≈ 0 | 0.02 ms | 95.1% |
| 1273 | `SkinTemplate::buildPersonalUrls` | user | — | 3.1 ms | — | 4.4 ms | — | C ≈ 0 | 0.02 ms | 95.1% |
| 1274 | `SqlBagOStuff::buildExistenceConditions` | user | 0.3 | 49.2 µs | 98.3 µs | 145.2 µs | 511.3 µs | C ≈ 0 | 0.02 ms | 95.1% |
| 1275 | `Symfony\Component\Yaml\Inline::parseTag` | user | — | 192 ns | — | 762 ns | — | C ≈ 0 | 0.02 ms | 95.1% |
| 1276 | `Symfony\Component\Yaml\Parser::moveToPreviousLine` | user | — | 192 ns | — | 1.8 µs | — | C ≈ 0 | 0.02 ms | 95.1% |
| 1277 | `WP_Admin_Bar::initialize` | user | 0.3 | 196.6 µs | 393.2 µs | 3.6 ms | 17.8 ms | C ≈ 0 | 0.02 ms | 95.1% |
| 1278 | `WP_Block_Bindings_Registry::register` | user | 1.8 | 1.5 µs | 12.3 µs | 44.4 µs | 110.2 µs | C ≈ 0 | 0.02 ms | 95.1% |
| 1279 | `WP_Block_Pattern_Categories_Registry::register` | user | 8.3 | 768 ns | 6.1 µs | 36.0 µs | 35.0 µs | C ≈ 0 | 0.02 ms | 95.1% |
| 1280 | `WP_Block_Patterns_Registry::get_content` | user | 0.2 | 49.2 µs | 98.3 µs | 125.3 µs | 196.3 µs | C ≈ 0 | 0.02 ms | 95.1% |
| 1281 | `WP_Font_Face_Resolver::get_fonts_from_style_variations` | user | 0.3 | 12.6 ms | 100.7 ms | 16.9 ms | 158.9 ms | C ≈ 0 | 0.02 ms | 95.1% |
| 1282 | `WP_HTML_Tag_Processor::get_decoded_attribute_value` | user | 1.2 | 768 ns | 12.3 µs | 33.8 µs | 65.5 µs | 6.00 | 0.02 ms | 95.1% |
| 1283 | `WP_HTML_Text_Replacement::__construct` | user | 47.1 | 96 ns | 384 ns | 25.3 µs | 26.3 µs | 2.25 | 0.02 ms | 95.1% |
| 1284 | `WP_Interactivity_API::add_load_on_client_navigation_attribute_to_script_modules` | user | 16.7 | 96 ns | 384 ns | 29.5 µs | 26.2 µs | 6.00 | 0.02 ms | 95.2% |
| 1285 | `WP_Interactivity_API_Directives_Processor::has_and_visits_its_closer_tag` | user | — | 768 ns | — | 20.5 µs | — | C ≈ 0 | 0.02 ms | 95.2% |
| 1286 | `WP_Locale::register_globals` | user | 0.4 | 768 ns | 12.3 µs | 2.5 µs | 33.3 µs | C ≈ 0 | 0.02 ms | 95.2% |
| 1287 | `WP_Meta_Query::get_sql` | user | 1.3 | 6.1 µs | 24.6 µs | 203.1 µs | 1.1 ms | 6.00 | 0.02 ms | 95.2% |
| 1288 | `WP_Object_Cache::get_multiple` | user | 8.4 | 1.5 µs | 6.1 µs | 35.0 µs | 104.6 µs | 3.50 | 0.02 ms | 95.2% |
| 1289 | `WP_Post_Type::add_hooks` | user | 11.5 | 1.5 µs | 12.3 µs | 33.5 µs | 71.2 µs | 6.00 | 0.02 ms | 95.2% |
| 1290 | `WP_Posts_List_Table::handle_row_actions` | user | 4.8 | 96 ns | 384 ns | 744.0 µs | 3.3 ms | 6.00 | 0.02 ms | 95.2% |
| 1291 | `WP_REST_Request::get_param` | user | 13.6 | 1.5 µs | 12.3 µs | 38.4 µs | 196.8 µs | C ≈ 0 | 0.02 ms | 95.2% |
| 1292 | `WP_REST_Request::is_json_content_type` | user | 30.3 | 768 ns | 3.1 µs | 25.7 µs | 107.2 µs | C ≈ 0 | 0.02 ms | 95.2% |
| 1293 | `WP_REST_Server::register_route` | user | 5.2 | 384 ns | 1.5 µs | 22.5 µs | 31.4 µs | C ≈ 0 | 0.02 ms | 95.2% |
| 1294 | `WP_REST_Taxonomies_Controller::prepare_item_for_response` | user | 0.3 | 98.3 µs | 786.4 µs | 168.1 µs | 1.0 ms | C ≈ 0 | 0.02 ms | 95.2% |
| 1295 | `WP_Recovery_Mode::initialize` | user | 0.4 | 49.2 µs | 196.6 µs | 110.9 µs | 460.2 µs | C ≈ 0 | 0.02 ms | 95.3% |
| 1296 | `WP_Script_Modules::get_dependents` | user | 0.0 | 12.3 µs | 196.6 µs | 83.1 µs | 210.7 µs | 6.00 | 0.02 ms | 95.3% |
| 1297 | `WP_Script_Modules::get_queue` | user | — | 96 ns | — | 24.9 µs | — | C ≈ 0 | 0.02 ms | 95.3% |
| 1298 | `WP_Style_Engine::is_valid_style_value` | user | — | 48 ns | — | 25.9 µs | — | 6.00 | 0.02 ms | 95.3% |
| 1299 | `WP_Tax_Query::get_sql_for_clause` | user | 0.8 | 196.6 µs | 786.4 µs | 1.5 ms | 2.6 ms | C ≈ 0 | 0.02 ms | 95.3% |
| 1300 | `WP_Taxonomy::get_default_labels` | user | 5.9 | 96 ns | 384 ns | 95.7 µs | 548.2 µs | C ≈ 0 | 0.02 ms | 95.3% |
| 1301 | `WP_Textdomain_Registry::get` | user | 5.3 | 768 ns | 3.1 µs | 124.2 µs | 277.7 µs | C ≈ 0 | 0.02 ms | 95.3% |
| 1302 | `WP_Theme::is_block_theme` | user | 4.7 | 96 ns | 768 ns | 63.8 µs | 184.3 µs | C ≈ 0 | 0.02 ms | 95.3% |
| 1303 | `WP_Theme::scandir` | user | 0.5 | 24.6 µs | 49.2 µs | 548.9 µs | 1.5 ms | C ≈ 0 | 0.02 ms | 95.3% |
| 1304 | `WP_Theme_JSON::do_opt_in_into_settings` | user | 0.3 | 12.3 µs | 98.3 µs | 75.6 µs | 246.4 µs | C ≈ 0 | 0.02 ms | 95.3% |
| 1305 | `WP_Theme_JSON::get_style_nodes` | user | 0.2 | 98.3 µs | 393.2 µs | 246.9 µs | 781.8 µs | 6.00 | 0.02 ms | 95.3% |
| 1306 | `WP_Theme_JSON::get_stylesheet` | user | 0.2 | 393.2 µs | 3.1 ms | 6.1 ms | 36.0 ms | C ≈ 0 | 0.02 ms | 95.3% |
| 1307 | `WP_Theme_JSON_Resolver::translate` | user | 11.2 | 12.3 µs | 98.3 µs | 220.7 µs | 1.0 ms | 6.00 | 0.02 ms | 95.4% |
| 1308 | `WP_User::for_site` | user | 7.2 | 12.3 µs | 49.2 µs | 507.1 µs | 1.3 ms | 3.50 | 0.02 ms | 95.4% |
| 1309 | `WP_User::get_caps_data` | user | 7.2 | 6.1 µs | 24.6 µs | 487.9 µs | 1.2 ms | C ≈ 0 | 0.02 ms | 95.4% |
| 1310 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::__construct` | user | 1.1 | 6.1 µs | 24.6 µs | 92.4 µs | 389.8 µs | C ≈ 0 | 0.02 ms | 95.4% |
| 1311 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::determinekeyGroupForStats` | user | 10.6 | 384 ns | 1.5 µs | 21.1 µs | 39.1 µs | C ≈ 0 | 0.02 ms | 95.4% |
| 1312 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::lock` | user | 0.1 | 393.2 µs | 786.4 µs | 575.2 µs | 1.3 ms | C ≈ 0 | 0.02 ms | 95.4% |
| 1313 | `Wikimedia\ObjectCache\WANObjectCache::parsePurgeValue` | user | 3.5 | 384 ns | 768 ns | 2.3 µs | 18.7 µs | C ≈ 0 | 0.02 ms | 95.4% |
| 1314 | `Wikimedia\ObjectCache\WANObjectCache::wrap` | user | 3.4 | 384 ns | 3.1 µs | 12.4 µs | 28.6 µs | 6.00 | 0.02 ms | 95.4% |
| 1315 | `Wikimedia\Parsoid\Core\TOCData::__construct` | user | — | 768 ns | — | 10.8 µs | — | C ≈ 0 | 0.02 ms | 95.4% |
| 1316 | `Wikimedia\Parsoid\Utils\DOMUtils::parseHTML` | user | — | 98.3 µs | — | 799.5 µs | — | 1.83 | 0.02 ms | 95.4% |
| 1317 | `Wikimedia\Rdbms\Database::begin` | user | 0.1 | 196.6 µs | 393.2 µs | 482.1 µs | 1.0 ms | C ≈ 0 | 0.02 ms | 95.4% |
| 1318 | `Wikimedia\Rdbms\DatabaseDomain::getDatabase` | user | 60.6 | 48 ns | 192 ns | 19.6 µs | 44.7 µs | 6.00 | 0.02 ms | 95.5% |
| 1319 | `Wikimedia\Rdbms\DatabaseFactory::getClass` | user | 1.8 | 1.5 µs | 6.1 µs | 37.2 µs | 53.5 µs | 6.00 | 0.02 ms | 95.5% |
| 1320 | `Wikimedia\Rdbms\LBFactory::logIfMultiDbTransaction` | user | 0.6 | 6.1 µs | 24.6 µs | 29.6 µs | 74.1 µs | C ≈ 0 | 0.02 ms | 95.5% |
| 1321 | `Wikimedia\Rdbms\Platform\SQLPlatform::makeWhereFrom2d` | user | 0.0 | 24.6 µs | 98.3 µs | 80.8 µs | 189.0 µs | C ≈ 0 | 0.02 ms | 95.5% |
| 1322 | `Wikimedia\Rdbms\Replication\MysqlReplicationReporter::getApproximateLagStatus` | user | 0.2 | 24.6 µs | 98.3 µs | 62.2 µs | 181.5 µs | C ≈ 0 | 0.02 ms | 95.5% |
| 1323 | `Wikimedia\Rdbms\ServerInfo::getServerDriver` | user | 1.6 | 192 ns | 768 ns | 1.1 µs | 26.2 µs | C ≈ 0 | 0.02 ms | 95.5% |
| 1324 | `Wikimedia\RemexHtml\TreeBuilder\InHead::startTag` | user | — | 12.3 µs | — | 51.1 µs | — | 2.67 | 0.02 ms | 95.5% |
| 1325 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::pop` | user | — | 3.1 µs | — | 31.0 µs | — | C ≈ 0 | 0.02 ms | 95.5% |
| 1326 | `WpOrg\Requests\Autoload::load` | user | 6.5 | 768 ns | 6.1 µs | 47.1 µs | 170.3 µs | 6.00 | 0.02 ms | 95.5% |
| 1327 | `_e` | user | 16.0 | 768 ns | 6.1 µs | 61.7 µs | 73.3 µs | 6.00 | 0.02 ms | 95.5% |
| 1328 | `_prime_term_caches` | user | 9.2 | 1.5 µs | 12.3 µs | 504.0 µs | 746.2 µs | C ≈ 0 | 0.02 ms | 95.5% |
| 1329 | `_x` | user | 239.9 | 768 ns | 6.1 µs | 949.7 µs | 90.1 µs | 1.33 | 0.02 ms | 95.5% |
| 1330 | `add_rewrite_tag` | user | 1.8 | 1.5 µs | 6.1 µs | 29.4 µs | 55.3 µs | C ≈ 0 | 0.02 ms | 95.6% |
| 1331 | `apply_block_hooks_to_content_from_post_object` | user | 1.3 | 49.2 µs | 393.2 µs | 1.1 ms | 1.1 ms | C ≈ 0 | 0.02 ms | 95.6% |
| 1332 | `array_flip` | built-in | 21.3 | 192 ns | 768 ns | 25.9 µs | 37.4 µs | 6.00 | 0.02 ms | 95.6% |
| 1333 | `array_splice` | built-in | 0.6 | 384 ns | 768 ns | 14.1 µs | 5.4 µs | 6.00 | 0.02 ms | 95.6% |
| 1334 | `build_query` | user | 39.2 | 768 ns | 3.1 µs | 43.0 µs | 69.0 µs | C ≈ 0 | 0.02 ms | 95.6% |
| 1335 | `create_initial_theme_features` | user | 0.4 | 98.3 µs | 786.4 µs | 234.9 µs | 1.6 ms | C ≈ 0 | 0.02 ms | 95.6% |
| 1336 | `doing_filter` | user | 3.9 | 384 ns | 1.5 µs | 29.7 µs | 28.0 µs | C ≈ 0 | 0.02 ms | 95.6% |
| 1337 | `get_admin_url` | user | 12.7 | 12.3 µs | 49.2 µs | 79.8 µs | 270.1 µs | C ≈ 0 | 0.02 ms | 95.6% |
| 1338 | `get_home_url` | user | 15.0 | 12.3 µs | 49.2 µs | 128.9 µs | 205.6 µs | 2.25 | 0.02 ms | 95.6% |
| 1339 | `get_permalink` | user | 1.8 | 24.6 µs | 98.3 µs | 101.4 µs | 517.6 µs | 3.50 | 0.02 ms | 95.6% |
| 1340 | `get_post_mime_types` | user | 0.1 | 786.4 µs | 1.6 ms | 1.1 ms | 3.3 ms | 1.56 | 0.02 ms | 95.6% |
| 1341 | `get_site_option` | user | 9.0 | 12.3 µs | 49.2 µs | 596.4 µs | 1.4 ms | 6.00 | 0.02 ms | 95.7% |
| 1342 | `hash_hmac` | built-in | 6.5 | 1.5 µs | 3.1 µs | 716.8 µs | 186.2 µs | 1.23 | 0.02 ms | 95.7% |
| 1343 | `ini_get` | built-in | 5.2 | 384 ns | 768 ns | 27.5 µs | 18.6 µs | C ≈ 0 | 0.02 ms | 95.7% |
| 1344 | `is_embed` | user | 1.9 | 768 ns | 3.1 µs | 24.4 µs | 9.1 µs | 6.00 | 0.02 ms | 95.7% |
| 1345 | `mysqli_more_results` | built-in | 10.6 | 192 ns | 384 ns | 19.9 µs | 28.1 µs | C ≈ 0 | 0.02 ms | 95.7% |
| 1346 | `mysqli_result::fetch_object` | built-in | 1.6 | 1.5 µs | 3.1 µs | 15.0 µs | 32.7 µs | 2.25 | 0.02 ms | 95.7% |
| 1347 | `normalizer_normalize` | built-in | 1.6 | 384 ns | 768 ns | 379.6 µs | 24.1 µs | 6.00 | 0.02 ms | 95.7% |
| 1348 | `ob_end_flush` | built-in | 0.5 | 12.3 µs | 24.6 µs | 212.2 µs | 292.6 µs | 1.56 | 0.02 ms | 95.7% |
| 1349 | `remove_query_arg` | user | 1.5 | 24.6 µs | 196.6 µs | 134.8 µs | 1.1 ms | C ≈ 0 | 0.02 ms | 95.7% |
| 1350 | `rest_filter_response_by_context` | user | 4.7 | 768 ns | 3.1 µs | 30.9 µs | 126.8 µs | C ≈ 0 | 0.02 ms | 95.7% |
| 1351 | `rest_send_allow_header` | user | 1.2 | 393.2 µs | 1.6 ms | 799.8 µs | 4.4 ms | C ≈ 0 | 0.02 ms | 95.7% |
| 1352 | `sanitize_title` | user | 7.2 | 12.3 µs | 49.2 µs | 100.8 µs | 245.1 µs | 3.50 | 0.02 ms | 95.7% |
| 1353 | `strip_core_block_namespace` | user | 23.0 | 384 ns | 1.5 µs | 23.6 µs | 30.3 µs | C ≈ 0 | 0.02 ms | 95.8% |
| 1354 | `substr_compare` | built-in | 2.3 | 96 ns | 192 ns | 24.7 µs | 2.4 µs | 6.00 | 0.02 ms | 95.8% |
| 1355 | `taxonomy_exists` | user | 17.7 | 96 ns | 384 ns | 14.0 µs | 25.4 µs | C ≈ 0 | 0.02 ms | 95.8% |
| 1356 | `wfDebug` | user | 1.2 | 6.1 µs | 12.3 µs | 26.8 µs | 75.1 µs | C ≈ 0 | 0.02 ms | 95.8% |
| 1357 | `wp_admin_bar_new_content_menu` | user | 0.2 | 98.3 µs | 786.4 µs | 219.1 µs | 1.4 ms | C ≈ 0 | 0.02 ms | 95.8% |
| 1358 | `wp_apply_generated_classname_support` | user | — | 3.1 µs | — | 28.8 µs | — | 6.00 | 0.02 ms | 95.8% |
| 1359 | `wp_cache_add_multiple` | user | 2.7 | 3.1 µs | 24.6 µs | 40.2 µs | 310.0 µs | C ≈ 0 | 0.02 ms | 95.8% |
| 1360 | `wp_dependencies_unique_hosts` | user | 0.2 | 24.6 µs | 98.3 µs | 57.7 µs | 293.9 µs | C ≈ 0 | 0.02 ms | 95.8% |
| 1361 | `wp_get_object_terms` | user | 0.3 | 786.4 µs | 1.6 ms | 1.3 ms | 4.4 ms | 6.00 | 0.02 ms | 95.8% |
| 1362 | `wp_hash` | user | 5.4 | 3.1 µs | 24.6 µs | 66.3 µs | 192.3 µs | 2.67 | 0.02 ms | 95.8% |
| 1363 | `wp_kses` | user | 2.6 | 24.6 µs | 98.3 µs | 233.0 µs | 1.1 ms | C ≈ 0 | 0.02 ms | 95.8% |
| 1364 | `wp_register_spacing_support` | user | 41.8 | 192 ns | 768 ns | 33.5 µs | 29.5 µs | 6.00 | 0.02 ms | 95.9% |
| 1365 | `wp_strip_inline_note_markers` | user | — | 384 ns | — | 16.6 µs | — | C ≈ 0 | 0.02 ms | 95.9% |
| 1366 | `wp_style_engine_get_styles` | user | — | 3.1 µs | — | 113.5 µs | — | 2.25 | 0.02 ms | 95.9% |
| 1367 | `wp_theme_has_theme_json` | user | 3.2 | 6.1 µs | 24.6 µs | 85.4 µs | 267.0 µs | C ≈ 0 | 0.02 ms | 95.9% |
| 1368 | `wpdb::check_safe_collation` | user | 11.0 | 1.5 µs | 12.3 µs | 35.0 µs | 89.8 µs | 2.67 | 0.02 ms | 95.9% |
| 1369 | `{closure} script-loader.php:3582` | user | — | — | — | — | — | C ≈ 0 | 0.02 ms | 95.9% |
| 1370 | `{closure:ComposerAutoloaderInit_mediawiki_vendor::getLoader():42}` † | user | 1.1 | 768 ns | 12.3 µs | 18.1 µs | 42.8 µs | 5.05 | 0.02 ms | 95.9% |
| 1371 | `MediaWiki\Config\ServiceOptions::assertRequiredOptions` | user | 4.4 | 192 ns | 768 ns | 1.5 µs | 20.0 µs | 2.33 | 0.02 ms | 95.9% |
| 1372 | `MediaWiki\HookContainer\HookRunner::onParserAfterTidy` | user | — | 1.5 µs | — | 19.2 µs | — | 5.00 | 0.02 ms | 95.9% |
| 1373 | `MediaWiki\Language\Language::msg` | user | 0.5 | 3.1 µs | 12.3 µs | 34.4 µs | 52.4 µs | 3.00 | 0.02 ms | 95.9% |
| 1374 | `MediaWiki\Linker\LinkRenderer::makeExternalLink` | user | — | 24.6 µs | — | 863.5 µs | — | 5.00 | 0.02 ms | 95.9% |
| 1375 | `MediaWiki\Linker\Linker::getContextFromMain` | user | — | 1.5 µs | — | 32.3 µs | — | 5.00 | 0.02 ms | 95.9% |
| 1376 | `MediaWiki\MediaWikiEntryPoint::flushOutputBuffer` | user | 0.1 | 98.3 µs | 196.6 µs | 235.5 µs | 349.1 µs | 5.00 | 0.02 ms | 95.9% |
| 1377 | `MediaWiki\Parser\CacheTime::getCacheExpiry` | user | — | 3.1 µs | — | 38.8 µs | — | 1.80 | 0.02 ms | 96.0% |
| 1378 | `MediaWiki\Parser\PPDStackElement_Hash::__construct` | user | — | 1.5 µs | — | 24.3 µs | — | 2.33 | 0.02 ms | 96.0% |
| 1379 | `MediaWiki\Parser\Parser::transformMsg` | user | — | 196.6 µs | — | 8.9 ms | — | 5.00 | 0.02 ms | 96.0% |
| 1380 | `MediaWiki\Parser\ParserOptions::getTargetLanguage` | user | — | 1.5 µs | — | 35.7 µs | — | 5.00 | 0.02 ms | 96.0% |
| 1381 | `MediaWiki\Parser\ParserOptions::registerWatcher` | user | — | 1.5 µs | — | 41.3 µs | — | 1.67 | 0.02 ms | 96.0% |
| 1382 | `MediaWiki\Parser\ParserOutput::getText` | user | — | 196.6 µs | — | 1.2 ms | — | 5.00 | 0.02 ms | 96.0% |
| 1383 | `MediaWiki\Parser\Sanitizer::escapeIdForAttribute` | user | — | 3.1 µs | — | 30.0 µs | — | 3.00 | 0.02 ms | 96.0% |
| 1384 | `MediaWiki\Parser\StripState::getLimitReport` | user | — | 768 ns | — | 27.6 µs | — | 5.00 | 0.02 ms | 96.0% |
| 1385 | `MediaWiki\Registration\ExtensionProcessor::extractSkins` | user | 0.5 | 1.5 µs | 6.1 µs | 20.6 µs | 44.6 µs | 5.00 | 0.02 ms | 96.0% |
| 1386 | `MediaWiki\Registration\ExtensionRegistry::getInstance` | user | 6.6 | 192 ns | 384 ns | 3.0 µs | 40.5 µs | 5.00 | 0.02 ms | 96.0% |
| 1387 | `MediaWiki\ResourceLoader\FilePath::__construct` | user | 33.8 | 192 ns | 192 ns | 24.0 µs | 26.8 µs | 3.00 | 0.02 ms | 96.0% |
| 1388 | `MediaWiki\ResourceLoader\Module::getFileDependencies` | user | 8.8 | 1.5 µs | 6.1 µs | 12.6 µs | 52.2 µs | 5.00 | 0.02 ms | 96.0% |
| 1389 | `MediaWiki\ResourceLoader\Module::getVary` | user | 19.2 | 768 ns | 3.1 µs | 15.8 µs | 65.3 µs | 5.00 | 0.02 ms | 96.0% |
| 1390 | `MediaWiki\ResourceLoader\ResourceLoader::trimArray` | user | 10.2 | 384 ns | 1.5 µs | 14.1 µs | 28.5 µs | 3.00 | 0.02 ms | 96.0% |
| 1391 | `MediaWiki\Revision\RevisionStore::getKnownCurrentRevision` | user | 0.0 | 786.4 µs | 3.1 ms | 2.0 ms | 7.1 ms | 3.00 | 0.02 ms | 96.0% |
| 1392 | `MediaWiki\Session\SessionBackend::__construct` | user | 0.1 | 196.6 µs | 786.4 µs | 347.3 µs | 1.7 ms | 5.00 | 0.02 ms | 96.1% |
| 1393 | `MediaWiki\Skin\SkinComponentLink::applyLinkTitleAttribs` | user | — | 98.3 µs | — | 5.1 ms | — | 2.00 | 0.02 ms | 96.1% |
| 1394 | `MediaWiki\Title\Title::assertWiki` | user | 0.5 | 384 ns | 3.1 µs | 4.0 µs | 13.2 µs | 5.00 | 0.02 ms | 96.1% |
| 1395 | `MediaWiki\Title\Title::getFieldFromPageStore` | user | 0.2 | 786.4 µs | 1.6 ms | 1.8 ms | 6.7 ms | 2.00 | 0.02 ms | 96.1% |
| 1396 | `MediaWiki\Title\Title::getTitleFormatter` | user | 0.0 | 1.5 µs | 6.1 µs | 31.5 µs | 8.5 µs | 5.00 | 0.02 ms | 96.1% |
| 1397 | `MediaWiki\Title\Title::inNamespace` | user | — | 3.1 µs | — | 15.8 µs | — | 5.00 | 0.02 ms | 96.1% |
| 1398 | `MediaWiki\Title\TitleValue::isExternal` | user | 0.6 | 384 ns | 1.5 µs | 26.2 µs | 5.2 µs | 5.00 | 0.02 ms | 96.1% |
| 1399 | `MediaWiki\User\User::assertWiki` | user | 1.6 | 384 ns | 1.5 µs | 18.2 µs | 27.6 µs | 5.00 | 0.02 ms | 96.1% |
| 1400 | `OOUI\Tag::toString` | user | — | 12.3 µs | — | 257.3 µs | — | 2.00 | 0.02 ms | 96.1% |
| 1401 | `RecursiveDirectoryIterator::__construct` | built-in | 3.5 | 6.1 µs | 12.3 µs | 71.0 µs | 116.8 µs | 1.33 | 0.02 ms | 96.1% |
| 1402 | `Skin::buildNavUrls` | user | — | 393.2 µs | — | 1.2 ms | — | 5.00 | 0.02 ms | 96.1% |
| 1403 | `Skin::getDefaultModules` | user | — | 98.3 µs | — | 299.6 µs | — | 5.00 | 0.02 ms | 96.1% |
| 1404 | `Skin::getPortletData` | user | — | 1.6 ms | — | 10.5 ms | — | 5.00 | 0.02 ms | 96.1% |
| 1405 | `Skin::getTemplateData` | user | — | 25.2 ms | — | 30.5 ms | — | 5.00 | 0.02 ms | 96.1% |
| 1406 | `SqlBagOStuff::getConnectionViaLoadBalancer` | user | 0.7 | 49.2 µs | 196.6 µs | 2.3 ms | 9.0 ms | 3.00 | 0.02 ms | 96.2% |
| 1407 | `WP_HTML_Tag_Processor::add_class` | user | 0.6 | 192 ns | 1.5 µs | 22.5 µs | 22.2 µs | 5.00 | 0.02 ms | 96.2% |
| 1408 | `WP_Query::parse_tax_query` | user | 2.2 | 6.1 µs | 24.6 µs | 49.8 µs | 120.8 µs | 2.00 | 0.02 ms | 96.2% |
| 1409 | `WP_Query::setup_postdata` | user | 1.4 | 6.1 µs | 49.2 µs | 155.7 µs | 235.9 µs | 5.00 | 0.02 ms | 96.2% |
| 1410 | `WP_Screen::get` | user | 0.6 | 6.1 µs | 24.6 µs | 91.2 µs | 131.4 µs | 5.00 | 0.02 ms | 96.2% |
| 1411 | `WP_Scripts::add_data` | user | 17.6 | 768 ns | 3.1 µs | 33.0 µs | 51.3 µs | 3.00 | 0.02 ms | 96.2% |
| 1412 | `WP_Scripts::all_deps` | user | 23.3 | 3.1 µs | 24.6 µs | 979.8 µs | 3.9 ms | 5.00 | 0.02 ms | 96.2% |
| 1413 | `WP_Scripts::get_eligible_loading_strategy` | user | 18.1 | 384 ns | 3.1 µs | 54.4 µs | 38.9 µs | 3.00 | 0.02 ms | 96.2% |
| 1414 | `WP_Scripts::is_delayed_strategy` | user | 20.4 | 192 ns | 1.5 µs | 46.1 µs | 30.7 µs | 5.00 | 0.02 ms | 96.2% |
| 1415 | `WP_Scripts::is_valid_fetchpriority` | user | 142.0 | 24 ns | 192 ns | 32.7 µs | 29.4 µs | 3.00 | 0.02 ms | 96.2% |
| 1416 | `WP_Style_Engine_CSS_Declarations::add_declaration` | user | — | 1.5 µs | — | 29.9 µs | — | 5.00 | 0.02 ms | 96.2% |
| 1417 | `WP_Tax_Query::get_sql_for_query` | user | 1.1 | 3.1 µs | 786.4 µs | 1.5 ms | 2.7 ms | 5.00 | 0.02 ms | 96.2% |
| 1418 | `WP_Taxonomy::add_rewrite_rules` | user | 5.8 | 96 ns | 768 ns | 38.1 µs | 116.8 µs | 2.33 | 0.02 ms | 96.2% |
| 1419 | `WP_Theme_JSON::get_raw_data` | user | 14.2 | 96 ns | 384 ns | 4.7 µs | 24.2 µs | 2.33 | 0.02 ms | 96.2% |
| 1420 | `WP_User_Query::prepare_query` | user | 0.1 | 196.6 µs | 786.4 µs | 355.3 µs | 1.6 ms | 5.00 | 0.02 ms | 96.3% |
| 1421 | `Wikimedia\ObjectCache\HashBagOStuff::__construct` | user | 0.3 | 12.3 µs | 49.2 µs | 41.4 µs | 103.7 µs | 2.33 | 0.02 ms | 96.3% |
| 1422 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::add` | user | 3.8 | 3.1 µs | 3.1 µs | 30.6 µs | 73.0 µs | 5.00 | 0.02 ms | 96.3% |
| 1423 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::getMulti` | user | 0.8 | 3.1 µs | 12.3 µs | 4.3 ms | 11.7 ms | 2.33 | 0.02 ms | 96.3% |
| 1424 | `Wikimedia\ObjectCache\WANObjectCache::getProcessCache` | user | 0.4 | 384 ns | 3.1 µs | 7.5 µs | 35.7 µs | 5.00 | 0.02 ms | 96.3% |
| 1425 | `Wikimedia\ObjectCache\WANObjectCache::processCheckKeys` | user | 3.6 | 384 ns | 6.1 µs | 39.7 µs | 80.8 µs | 5.00 | 0.02 ms | 96.3% |
| 1426 | `Wikimedia\Parsoid\Wt2Html\TreeBuilder\DOMBuilder::__construct` | user | — | 3.1 µs | — | 48.9 µs | — | 2.33 | 0.02 ms | 96.3% |
| 1427 | `Wikimedia\Rdbms\Database::beginIfImplied` | user | 27.4 | 768 ns | 1.5 µs | 502.0 µs | 1.1 ms | 1.44 | 0.02 ms | 96.3% |
| 1428 | `Wikimedia\Rdbms\LBFactory::getLoadBalancer` | user | 29.1 | 768 ns | 1.5 µs | 21.6 µs | 72.3 µs | 5.00 | 0.02 ms | 96.3% |
| 1429 | `Wikimedia\Rdbms\LoadBalancer::approvePrimaryChanges` | user | 0.6 | 12.3 µs | 24.6 µs | 67.3 µs | 195.2 µs | 5.00 | 0.02 ms | 96.3% |
| 1430 | `Wikimedia\Rdbms\LoadBalancer::commitPrimaryChanges` | user | 0.6 | 6.1 µs | 24.6 µs | 536.2 µs | 940.2 µs | 3.00 | 0.02 ms | 96.3% |
| 1431 | `Wikimedia\Rdbms\LoadBalancer::configure` | user | 0.1 | 49.2 µs | 196.6 µs | 82.8 µs | 484.6 µs | 5.00 | 0.02 ms | 96.3% |
| 1432 | `Wikimedia\Rdbms\MysqliResultWrapper::doFetchObject` | user | 1.6 | 3.1 µs | 12.3 µs | 28.8 µs | 55.7 µs | 5.00 | 0.02 ms | 96.3% |
| 1433 | `Wikimedia\Rdbms\Query::fieldHasBit` | user | 28.4 | 96 ns | 384 ns | 22.1 µs | 26.3 µs | 5.00 | 0.02 ms | 96.3% |
| 1434 | `Wikimedia\Rdbms\TransactionManager::consumeEndCallbacks` | user | 1.0 | 768 ns | 3.1 µs | 20.6 µs | 34.0 µs | 5.00 | 0.02 ms | 96.3% |
| 1435 | `Wikimedia\Rdbms\TransactionProfiler::silenceForScope` | user | 0.7 | 3.1 µs | 12.3 µs | 16.6 µs | 77.0 µs | 3.00 | 0.02 ms | 96.4% |
| 1436 | `Wikimedia\RemexHtml\Tokenizer\PlainAttributes::getObjects` | user | — | 192 ns | — | 2.0 µs | — | 5.00 | 0.02 ms | 96.4% |
| 1437 | `Wikimedia\RemexHtml\Tokenizer\PlainAttributes::offsetExists` | user | — | 192 ns | — | 889 ns | — | 2.33 | 0.02 ms | 96.4% |
| 1438 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::setFragmentContext` | user | — | 768 ns | — | 23.0 µs | — | 3.00 | 0.02 ms | 96.4% |
| 1439 | `Wikimedia\RemexHtml\TreeBuilder\ActiveFormattingElements::remove` | user | — | 1.5 µs | — | 21.6 µs | — | 5.00 | 0.02 ms | 96.4% |
| 1440 | `Wikimedia\RemexHtml\TreeBuilder\InRow::startTag` | user | — | 6.1 µs | — | 65.0 µs | — | 3.00 | 0.02 ms | 96.4% |
| 1441 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::generateImpliedEndTags` | user | — | 192 ns | — | 2.8 µs | — | 1.80 | 0.02 ms | 96.4% |
| 1442 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::reconstructAFE` | user | — | 384 ns | — | 21.1 µs | — | 2.33 | 0.02 ms | 96.4% |
| 1443 | `Wikimedia\Services\ServiceContainer::applyWiring` | user | 0.4 | 3.1 µs | 12.3 µs | 202.0 µs | 502.7 µs | 5.00 | 0.02 ms | 96.4% |
| 1444 | `Wikimedia\Stats\Metrics\BaseMetric::addSample` | user | 5.5 | 192 ns | 768 ns | 10.0 µs | 24.0 µs | 5.00 | 0.02 ms | 96.4% |
| 1445 | `Wikimedia\Stats\StatsCache::set` | user | 1.2 | 768 ns | 1.5 µs | 15.6 µs | 21.6 µs | 3.00 | 0.02 ms | 96.4% |
| 1446 | `Wikimedia\Timestamp\ConvertibleTimestamp::__construct` | user | 1.2 | 12.3 µs | 49.2 µs | 80.8 µs | 190.4 µs | 5.00 | 0.02 ms | 96.4% |
| 1447 | `Wikimedia\Timestamp\ConvertibleTimestamp::now` | user | 0.1 | 24.6 µs | 49.2 µs | 77.2 µs | 80.6 µs | 5.00 | 0.02 ms | 96.4% |
| 1448 | `_config_wp_siteurl` | user | 89.8 | 48 ns | 384 ns | 21.8 µs | 27.4 µs | 2.33 | 0.02 ms | 96.4% |
| 1449 | `_wptexturize_pushpop_element` | user | 5.3 | 384 ns | 1.5 µs | 22.1 µs | 24.0 µs | 5.00 | 0.02 ms | 96.5% |
| 1450 | `array_values` | built-in | 44.9 | 96 ns | 192 ns | 25.4 µs | 117.7 µs | 2.00 | 0.02 ms | 96.5% |
| 1451 | `current_action` | user | 95.7 | 192 ns | 1.5 µs | 32.0 µs | 43.0 µs | 2.33 | 0.02 ms | 96.5% |
| 1452 | `get_post_type_object` | user | 27.6 | 192 ns | 768 ns | 23.5 µs | 57.8 µs | 2.33 | 0.02 ms | 96.5% |
| 1453 | `get_the_content` | user | 1.2 | 24.6 µs | 98.3 µs | 208.7 µs | 441.5 µs | 5.00 | 0.02 ms | 96.5% |
| 1454 | `is_dir` | built-in | 14.4 | 1.5 µs | 1.5 µs | 68.1 µs | 50.4 µs | 1.36 | 0.02 ms | 96.5% |
| 1455 | `min` | built-in | 10.8 | 96 ns | 384 ns | 21.4 µs | 17.1 µs | 2.33 | 0.02 ms | 96.5% |
| 1456 | `pathinfo` | built-in | 77.9 | 192 ns | 384 ns | 27.1 µs | 35.4 µs | 1.80 | 0.02 ms | 96.5% |
| 1457 | `rest_default_additional_properties_to_false` | user | 26.6 | 192 ns | 1.5 µs | 36.3 µs | 77.8 µs | 2.33 | 0.02 ms | 96.5% |
| 1458 | `str_pad` | built-in | 18.0 | 96 ns | 384 ns | 956 ns | 18.7 µs | 5.00 | 0.02 ms | 96.5% |
| 1459 | `trailingslashit` | user | 56.9 | 384 ns | 1.5 µs | 37.7 µs | 35.9 µs | 3.00 | 0.02 ms | 96.5% |
| 1460 | `wp_cache_get_multiple` | user | 8.4 | 1.5 µs | 12.3 µs | 35.1 µs | 108.0 µs | 3.00 | 0.02 ms | 96.5% |
| 1461 | `wp_kses_uri_attributes` | user | 40.6 | 384 ns | 3.1 µs | 25.5 µs | 79.1 µs | 3.00 | 0.02 ms | 96.5% |
| 1462 | `wp_next_scheduled` | user | 3.5 | 24.6 µs | 98.3 µs | 76.7 µs | 352.3 µs | 2.00 | 0.02 ms | 96.5% |
| 1463 | `wp_parse_auth_cookie` | user | 5.3 | 3.1 µs | 12.3 µs | 29.1 µs | 72.9 µs | 2.33 | 0.02 ms | 96.5% |
| 1464 | `wp_recovery_mode` | user | 18.5 | 96 ns | 768 ns | 34.8 µs | 78.4 µs | 2.33 | 0.02 ms | 96.6% |
| 1465 | `wp_register_aria_label_support` | user | 41.8 | 192 ns | 768 ns | 22.7 µs | 37.2 µs | 3.00 | 0.02 ms | 96.6% |
| 1466 | `wp_register_icon` | user | 31.7 | 1.5 µs | 12.3 µs | 84.5 µs | 119.5 µs | 3.00 | 0.02 ms | 96.6% |
| 1467 | `wp_render_block_states_support` | user | — | 192 ns | — | 44.5 µs | — | 5.00 | 0.02 ms | 96.6% |
| 1468 | `wp_render_typography_support` | user | — | 384 ns | — | 31.7 µs | — | 2.33 | 0.02 ms | 96.6% |
| 1469 | `wp_script_modules` | user | 11.3 | 96 ns | 768 ns | 50.1 µs | 32.0 µs | 5.00 | 0.02 ms | 96.6% |
| 1470 | `wpdb::get_blog_prefix` | user | 13.6 | 192 ns | 1.5 µs | 24.9 µs | 22.4 µs | 3.00 | 0.02 ms | 96.6% |
| 1471 | `{closure} OOUIImageModule.php:148` | user | — | — | — | — | — | 5.00 | 0.02 ms | 96.6% |
| 1472 | `{closure:make_before_block_visitor():1614}` † | user | 2.6 | 96 ns | 24.6 µs | 51.3 µs | 113.6 µs | 2.81 | 0.01 ms | 96.6% |
| 1473 | `DateTime::setTimezone` | built-in | 3.4 | 768 ns | 768 ns | 27.1 µs | 41.8 µs | 1.50 | 0.01 ms | 96.6% |
| 1474 | `MediaWiki\Cache\LinkCache::isBadLink` | user | 0.2 | 12.3 µs | 24.6 µs | 561.3 µs | 2.5 ms | 2.50 | 0.01 ms | 96.6% |
| 1475 | `MediaWiki\Output\OutputPage::output` | user | — | 100.7 ms | — | 163.4 ms | — | 2.00 | 0.01 ms | 96.6% |
| 1476 | `MediaWiki\Parser\CoreMagicVariables::expand` | user | — | 6.1 µs | — | 75.4 µs | — | 2.50 | 0.01 ms | 96.6% |
| 1477 | `MediaWiki\ResourceLoader\FileModule::expandFileInfo` | user | 27.7 | 1.5 µs | 6.1 µs | 3.1 ms | 8.5 ms | 1.60 | 0.01 ms | 96.6% |
| 1478 | `MediaWiki\Settings\DynamicDefaultValues::applyDynamicDefaults` | user | 0.1 | 196.6 µs | 786.4 µs | 426.3 µs | 1.9 ms | 2.50 | 0.01 ms | 96.6% |
| 1479 | `MediaWiki\Settings\SettingsBuilder::applySettings` | user | 0.2 | 196.6 µs | 786.4 µs | 460.1 µs | 1.7 ms | 2.50 | 0.01 ms | 96.6% |
| 1480 | `MediaWiki\Tidy\RemexCompatBuilder::reconstructAFE` | user | — | 384 ns | — | 20.2 µs | — | 2.50 | 0.01 ms | 96.7% |
| 1481 | `MediaWiki\WikiMap\WikiMap::getCurrentWikiDbDomain` | user | 1.0 | 1.5 µs | 6.1 µs | 15.3 µs | 42.4 µs | 2.50 | 0.01 ms | 96.7% |
| 1482 | `MessageCache::parse` | user | — | 786.4 µs | — | 4.3 ms | — | 1.50 | 0.01 ms | 96.7% |
| 1483 | `Skin::getHookRunner` | user | — | 3.1 µs | — | 23.8 µs | — | 2.50 | 0.01 ms | 96.7% |
| 1484 | `SqlBagOStuff::doGet` | user | 0.2 | 786.4 µs | 1.6 ms | 3.4 ms | 12.4 ms | 2.00 | 0.01 ms | 96.7% |
| 1485 | `WP_Admin_Bar::add_node` | user | 6.0 | 1.5 µs | 6.1 µs | 33.4 µs | 101.6 µs | 2.50 | 0.01 ms | 96.7% |
| 1486 | `WP_Hook::do_action` | user | 8.7 | 196.6 µs | 786.4 µs | 30.8 ms | 238.6 ms | 2.00 | 0.01 ms | 96.7% |
| 1487 | `WP_Style_Engine_CSS_Declarations::filter_declaration` | user | — | 6.1 µs | — | 58.8 µs | — | 2.00 | 0.01 ms | 96.7% |
| 1488 | `WP_Theme_JSON::get_settings_values_by_slug` | user | 3.6 | 192 ns | 768 ns | 2.1 ms | 9.5 ms | 2.50 | 0.01 ms | 96.7% |
| 1489 | `Wikimedia\Assert\Assert::parameterType` | user | 3.5 | 1.5 µs | 6.1 µs | 34.3 µs | 63.5 µs | 2.50 | 0.01 ms | 96.7% |
| 1490 | `Wikimedia\ObjectCache\MediumSpecificBagOStuff::resolveSegments` | user | 44.3 | 384 ns | 1.5 µs | 34.8 µs | 55.8 µs | 1.75 | 0.01 ms | 96.7% |
| 1491 | `Wikimedia\ObjectCache\WANObjectCache::yieldStampedeLock` | user | 0.6 | 192 ns | 384 ns | 10.1 µs | 25.8 µs | 2.00 | 0.01 ms | 96.7% |
| 1492 | `Wikimedia\ObjectFactory\ObjectFactory::createObject` | user | 1.0 | 12.3 µs | 196.6 µs | 3.2 ms | 9.9 ms | 2.50 | 0.01 ms | 96.7% |
| 1493 | `Wikimedia\Rdbms\Database::getSessionLagStatus` | user | 3.1 | 1.5 µs | 6.1 µs | 74.9 µs | 210.8 µs | 2.00 | 0.01 ms | 96.7% |
| 1494 | `Wikimedia\Rdbms\DatabaseDomain::getSchema` | user | 85.0 | 96 ns | 192 ns | 17.7 µs | 25.4 µs | 1.75 | 0.01 ms | 96.7% |
| 1495 | `Wikimedia\Rdbms\SelectQueryBuilder::from` | user | 26.2 | 768 ns | 3.1 µs | 39.1 µs | 73.5 µs | 2.00 | 0.01 ms | 96.7% |
| 1496 | `Wikimedia\Rdbms\ServerInfo::hasReplicaServers` | user | 29.3 | 768 ns | 1.5 µs | 24.4 µs | 40.5 µs | 2.00 | 0.01 ms | 96.7% |
| 1497 | `Wikimedia\Rdbms\TransactionManager::getTrxId` | user | 27.5 | 96 ns | 192 ns | 20.2 µs | 20.4 µs | 1.75 | 0.01 ms | 96.7% |
| 1498 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::executeInternal` | user | — | 98.3 µs | — | 51.4 ms | — | 1.25 | 0.01 ms | 96.7% |
| 1499 | `Wikimedia\RemexHtml\TreeBuilder\ActiveFormattingElements::findElementByName` | user | — | 192 ns | — | 26.3 µs | — | 2.50 | 0.01 ms | 96.8% |
| 1500 | `Wikimedia\RemexHtml\TreeBuilder\TreeBuilder::closePInButtonScope` | user | — | 768 ns | — | 22.8 µs | — | 2.00 | 0.01 ms | 96.8% |
| 1501 | `Wikimedia\RequestTimeout\CriticalSectionScope::getId` | user | 116.3 | 96 ns | 192 ns | 25.1 µs | 25.8 µs | 1.43 | 0.01 ms | 96.8% |
| 1502 | `Wikimedia\WrappedStringList::compact` | user | — | 1.5 µs | — | 19.1 µs | — | 2.00 | 0.01 ms | 96.8% |
| 1503 | `date_create_immutable_from_format` | built-in | 3.2 | 1.5 µs | 3.1 µs | 26.0 µs | 36.9 µs | 2.00 | 0.01 ms | 96.8% |
| 1504 | `get_inline_data` | user | 0.8 | 196.6 µs | 1.6 ms | 389.2 µs | 2.1 ms | 2.50 | 0.01 ms | 96.8% |
| 1505 | `gmp_strval` | built-in | 10.4 | 768 ns | 1.5 µs | 47.6 µs | 35.4 µs | 2.50 | 0.01 ms | 96.8% |
| 1506 | `gzinflate` | built-in | 0.2 | 12.3 µs | 12.3 µs | 282.3 µs | 42.6 µs | 1.20 | 0.01 ms | 96.8% |
| 1507 | `register_rest_route` | user | 5.0 | 3.1 µs | 12.3 µs | 33.6 µs | 90.6 µs | 2.50 | 0.01 ms | 96.8% |
| 1508 | `str_repeat` | built-in | 0.8 | 96 ns | 384 ns | 12.7 µs | 20.3 µs | 2.50 | 0.01 ms | 96.8% |
| 1509 | `wp_cache_get_salted` | user | 3.9 | 1.5 µs | 6.1 µs | 34.9 µs | 45.0 µs | 2.50 | 0.01 ms | 96.8% |
| 1510 | `wp_get_layout_style` | user | — | 49.2 µs | — | 162.9 µs | — | 1.75 | 0.01 ms | 96.8% |
| 1511 | `wp_json_encode` | user | 28.6 | 768 ns | 3.1 µs | 1.5 ms | 3.6 ms | 2.50 | 0.01 ms | 96.8% |
| 1512 | `wp_nonce_tick` | user | 4.7 | 1.5 µs | 6.1 µs | 57.9 µs | 47.1 µs | 2.50 | 0.01 ms | 96.8% |
| 1513 | `wpdb::get_var` | user | 3.8 | 3.1 µs | 6.1 µs | 895.8 µs | 976.0 µs | 2.00 | 0.01 ms | 96.8% |
| 1514 | `Composer\Semver\VersionParser::normalize` | user | 0.7 | 3.1 µs | 12.3 µs | 29.1 µs | 63.3 µs | 1.50 | 0.01 ms | 96.8% |
| 1515 | `Composer\Semver\VersionParser::parseConstraints` | user | 0.5 | 12.3 µs | 49.2 µs | 117.2 µs | 303.2 µs | 1.67 | 0.01 ms | 96.8% |
| 1516 | `HtmlArmor::getHtml` | user | — | 384 ns | — | 51.3 µs | — | 1.50 | 0.01 ms | 96.8% |
| 1517 | `MediaWiki\Context\ContextSource::getConfig` | user | 0.6 | 768 ns | 6.1 µs | 10.8 µs | 29.0 µs | 1.50 | 0.01 ms | 96.8% |
| 1518 | `MediaWiki\Language\Language::caseFold` | user | 12.9 | 768 ns | 3.1 µs | 26.3 µs | 42.3 µs | 1.67 | 0.01 ms | 96.8% |
| 1519 | `MediaWiki\Language\Language::getCode` | user | 63.8 | 96 ns | 192 ns | 12.9 µs | 32.8 µs | 1.20 | 0.01 ms | 96.8% |
| 1520 | `MediaWiki\Parser\MagicWordArray::getRegexStart` | user | — | 3.1 µs | — | 51.3 µs | — | 1.50 | 0.01 ms | 96.9% |
| 1521 | `MediaWiki\Parser\Parser::callParserFunction` | user | — | 196.6 µs | — | 7.7 ms | — | 1.50 | 0.01 ms | 96.9% |
| 1522 | `MediaWiki\ResourceLoader\ResourceLoader::preloadModuleInfo` | user | 0.1 | 3.1 ms | 12.6 ms | 366.0 ms | 1.08 s | 1.67 | 0.01 ms | 96.9% |
| 1523 | `MediaWiki\ResourceLoader\ResourceLoader::register` | user | 0.2 | 6.1 µs | 24.6 µs | 244.0 µs | 1.3 ms | 1.29 | 0.01 ms | 96.9% |
| 1524 | `MediaWiki\Session\SessionInfo::__construct` | user | 0.5 | 3.1 µs | 12.3 µs | 96.6 µs | 307.7 µs | 1.67 | 0.01 ms | 96.9% |
| 1525 | `MediaWiki\Title\NamespaceInfo::isTalk` | user | 1.3 | 768 ns | 1.5 µs | 27.3 µs | 27.6 µs | 1.67 | 0.01 ms | 96.9% |
| 1526 | `Skin::addToSidebarPlain` | user | — | 1.6 ms | — | 1.7 ms | — | 1.40 | 0.01 ms | 96.9% |
| 1527 | `WP_HTML_Attribute_Token::__construct` | user | 136.2 | 96 ns | 384 ns | 24.2 µs | 168.5 µs | 1.13 | 0.01 ms | 96.9% |
| 1528 | `WP_Locale_Switcher::filter_locale` | user | 15.5 | 384 ns | 3.1 µs | 34.0 µs | 32.0 µs | 1.67 | 0.01 ms | 96.9% |
| 1529 | `WP_Theme_JSON::schema_in_root_and_per_origin` | user | 13.7 | 384 ns | 1.5 µs | 29.8 µs | 24.5 µs | 1.33 | 0.01 ms | 96.9% |
| 1530 | `Wikimedia\ObjectCache\WANObjectCache::makeSisterKey` | user | 10.4 | 768 ns | 768 ns | 17.5 µs | 37.9 µs | 1.22 | 0.01 ms | 96.9% |
| 1531 | `Wikimedia\Rdbms\Platform\SQLPlatform::makeOrderBy` | user | 26.6 | 192 ns | 384 ns | 23.4 µs | 28.2 µs | 1.40 | 0.01 ms | 96.9% |
| 1532 | `Wikimedia\Rdbms\TransactionIdentifier::__toString` | user | 26.4 | 192 ns | 768 ns | 19.6 µs | 24.9 µs | 1.18 | 0.01 ms | 96.9% |
| 1533 | `Wikimedia\RemexHtml\Tokenizer\Tokenizer::setEnableCdataCallback` | user | — | 192 ns | — | 1.2 µs | — | 1.50 | 0.01 ms | 96.9% |
| 1534 | `Wikimedia\Stats\Metrics\TimingMetric::setLabel` | user | 2.7 | 3.1 µs | 12.3 µs | 47.3 µs | 92.8 µs | 1.17 | 0.01 ms | 96.9% |
| 1535 | `do_blocks` | user | 0.4 | 1.6 ms | 24.6 µs | 48.4 ms | 80.1 µs | 1.67 | 0.01 ms | 96.9% |
| 1536 | `get_block_metadata_i18n_schema` | user | 41.4 | 96 ns | 384 ns | 78.9 µs | 189.5 µs | 1.67 | 0.01 ms | 96.9% |
| 1537 | `gmp_init` | built-in | 10.4 | 768 ns | 1.5 µs | 22.8 µs | 27.3 µs | 1.67 | 0.01 ms | 96.9% |
| 1538 | `rawurlencode` | built-in | 81.2 | 192 ns | 384 ns | 43.5 µs | 36.3 µs | 1.25 | 0.01 ms | 96.9% |
| 1539 | `uasort` | built-in | 0.1 | 768 ns | 12.3 µs | 5.8 µs | 15.5 µs | 1.67 | 0.01 ms | 96.9% |
| 1540 | `wp_enqueue_style` | user | 2.5 | 3.1 µs | 6.1 µs | 32.3 µs | 45.3 µs | 1.50 | 0.01 ms | 96.9% |
| 1541 | `wp_register_position_support` | user | 41.8 | 192 ns | 768 ns | 26.6 µs | 36.3 µs | 1.67 | 0.01 ms | 96.9% |
| 1542 | `DOMElement::hasAttribute` | built-in | — | 192 ns | — | 12.7 µs | — | 1.17 | 0.00 ms | 96.9% |
| 1543 | `MediaWiki\Html\Html::closeElement` | user | — | 384 ns | — | 20.6 µs | — | 1.14 | 0.00 ms | 96.9% |
| 1544 | `MediaWiki\Title\NamespaceInfo::getSubject` | user | 1.4 | 1.5 µs | 6.1 µs | 24.3 µs | 52.1 µs | 1.25 | 0.00 ms | 96.9% |
| 1545 | `MediaWiki\Title\Title::getNamespace` | user | 2.3 | 96 ns | 192 ns | 29.0 µs | 23.6 µs | 1.20 | 0.00 ms | 96.9% |
| 1546 | `NumberFormatter::setAttribute` | built-in | — | 3.1 µs | — | 20.7 µs | — | 1.25 | 0.00 ms | 96.9% |
| 1547 | `WP_HTML_Tag_Processor::sort_start_ascending` | user | 23.0 | 384 ns | 3.1 µs | 32.6 µs | 75.4 µs | 1.17 | 0.00 ms | 96.9% |
| 1548 | `Wikimedia\ObjectCache\EmptyBagOStuff::doGet` | user | 50.4 | 96 ns | 192 ns | 20.1 µs | 20.8 µs | 1.20 | 0.00 ms | 96.9% |
| 1549 | `Wikimedia\ObjectCache\EmptyBagOStuff::doSet` | user | 44.0 | 96 ns | 192 ns | 30.0 µs | 28.9 µs | 1.25 | 0.00 ms | 96.9% |
| 1550 | `Wikimedia\ObjectCache\Serialized\SerializedValueContainer::isSegmented` | user | 44.3 | 96 ns | 192 ns | 19.2 µs | 22.0 µs | 1.25 | 0.00 ms | 96.9% |
| 1551 | `Wikimedia\Stats\StatsFactory::getTiming` | user | 1.4 | 6.1 µs | 24.6 µs | 80.9 µs | 592.2 µs | 1.25 | 0.00 ms | 96.9% |
| 1552 | `do_action_ref_array` | user | 9.4 | 192 ns | 768 ns | 4.4 ms | 17.1 ms | 1.14 | 0.00 ms | 96.9% |
