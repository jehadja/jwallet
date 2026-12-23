<?php
// Transparent isolated fixture instrumentation. Never loaded by the pinned tree.
declare(strict_types=1);

namespace JwalletFixture {
    require_once __DIR__.'/../php-oracle/.work/reference/vendor/autoload.php';

    final class Tape
    {
        private static array $observed = [];
        private static array $expected = [];
        private static array $pending = [];
        private static ?string $violation = null;

        public static function begin(string $case): void
        {
            self::$observed = ['schema'=>'jwallet-host-fixture-tape-v1', 'case_id'=>$case, 'profile'=>null, 'fixtures'=>[], 'entropy'=>[]];
            self::$pending = [];
            self::$violation = null;
            self::$expected = [];
            if (getenv('JWALLET_FIXTURE_MODE') === 'replay') {
                self::$expected = json_decode(file_get_contents(getenv('JWALLET_FIXTURE_INPUT')), true, flags: JSON_THROW_ON_ERROR);
                self::require(self::$expected['schema'] === self::$observed['schema'] && self::$expected['case_id'] === $case, 'schema/case mismatch');
            }
        }

        private static function replay(): bool { return getenv('JWALLET_FIXTURE_MODE') === 'replay'; }

        public static function recordProfile(mixed $appTimezone): void
        {
            self::require(is_string($appTimezone) && $appTimezone !== '', 'missing application timezone');
            $profile = ['app_timezone'=>$appTimezone, 'php_default_timezone'=>date_default_timezone_get(),
                'php_version'=>PHP_VERSION, 'php_int_size'=>PHP_INT_SIZE,
                'precision'=>ini_get('precision'), 'serialize_precision'=>ini_get('serialize_precision')];
            if (self::$observed['profile'] !== null) { self::require(self::$observed['profile'] === $profile, 'application profile changed during case'); }
            if (self::replay()) { self::require((self::$expected['profile'] ?? null) === $profile, 'application profile differs from capture'); }
            self::$observed['profile'] = $profile;
        }

        private static function require(bool $condition, string $message): void
        {
            if (!$condition) { self::fail($message); }
        }

        private static function fail(string $message): never
        {
            self::$violation ??= 'Fixture tape: '.$message;
            throw new \LogicException(self::$violation);
        }

        public static function typed(mixed $value): array
        {
            return match (true) {
                $value === null => ['type'=>'null'],
                is_bool($value) => ['type'=>'bool', 'value'=>$value],
                is_int($value) => ['type'=>'int', 'value'=>(string)$value],
                is_string($value) => ['type'=>'string', 'value'=>$value],
                is_float($value) => ['type'=>'float64_bits', 'value'=>bin2hex(pack('E', $value))],
                default => self::fail('unsupported raw fixture value '.get_debug_type($value)),
            };
        }

        private static function untyped(array $value): mixed
        {
            return match ($value['type']) {
                'null' => null,
                'bool' => $value['value'],
                'int' => (int)$value['value'],
                'string' => $value['value'],
                'float64_bits' => unpack('E', hex2bin($value['value']))[1],
                default => self::fail('unsupported replay type'),
            };
        }

        private static function attributes(array $attributes): array
        {
            $result = [];
            foreach ($attributes as $name=>$value) { $result[] = ['name'=>(string)$name, 'value'=>self::typed($value)]; }
            return $result;
        }

        public static function entropy(string $channel, int $minimum, int $maximum): int
        {
            $index = count(self::$observed['entropy']);
            if (self::replay()) {
                $entry = self::$expected['entropy'][$index] ?? null;
                self::require($entry !== null && $entry['channel'] === $channel && $entry['minimum'] === $minimum && $entry['maximum'] === $maximum, 'entropy order/bounds mismatch');
                $value = $entry['value'];
                self::require(is_int($value) && $value >= $minimum && $value <= $maximum, 'entropy value out of range');
            } else { $value = \random_int($minimum, $maximum); }
            self::$observed['entropy'][] = ['channel'=>$channel, 'minimum'=>$minimum, 'maximum'=>$maximum, 'value'=>$value];
            return $value;
        }

        public static function creating(\Illuminate\Database\Eloquent\Model $model): void
        {
            try { self::onCreating($model); }
            catch (\Throwable $error) {
                self::$violation ??= 'Fixture tape: creating instrumentation failed: '.$error->getMessage();
                throw $error;
            }
        }

        private static function onCreating(\Illuminate\Database\Eloquent\Model $model): void
        {
            // Bounded prototype: generated host attributes only; explicit quantity is never overwritten.
            $generated = match ($model::class) {
                \Bavix\Wallet\Test\Infra\Models\Buyer::class,
                \Bavix\Wallet\Test\Infra\Models\User::class,
                \Bavix\Wallet\Test\Infra\Models\UserFloat::class,
                \Bavix\Wallet\Test\Infra\Models\UserConfirm::class,
                \Bavix\Wallet\Test\Infra\Models\UserDynamic::class,
                \Bavix\Wallet\Test\Infra\Models\UserCashier::class,
                \Bavix\Wallet\Test\Infra\Models\UserMulti::class => ['name', 'email'],
                \Bavix\Wallet\Test\Infra\Models\Manager::class => ['id', 'name', 'email'],
                \Bavix\Wallet\Test\Infra\Models\Item::class,
                \Bavix\Wallet\Test\Infra\Models\ItemMeta::class,
                \Bavix\Wallet\Test\Infra\Models\ItemTax::class,
                \Bavix\Wallet\Test\Infra\Models\ItemMinTax::class,
                \Bavix\Wallet\Test\Infra\Models\ItemMaxTax::class,
                \Bavix\Wallet\Test\Infra\Models\ItemDiscount::class,
                \Bavix\Wallet\Test\Infra\Models\ItemDiscountTax::class,
                \Bavix\Wallet\Test\Infra\Models\ItemMerchantFeeDeductible::class,
                \Bavix\Wallet\Test\Infra\Models\ItemMultiPrice::class,
                \Bavix\Wallet\Test\Infra\Models\ItemWallet::class => ['name', 'price'],
                default => self::fail('unsupported host model '.$model::class),
            };
            $index = count(self::$observed['fixtures']);
            $entry = ['class'=>$model::class, 'logical_table'=>$model->getTable(), 'key_name'=>$model->getKeyName(), 'date_format'=>$model->getDateFormat(),
                'generated_attributes'=>$generated, 'creating_attributes'=>self::attributes($model->getAttributes())];
            if (self::replay()) {
                $expected = self::$expected['fixtures'][$index] ?? null;
                self::require($expected !== null && $expected['class'] === $entry['class'] && $expected['logical_table'] === $entry['logical_table'] && $expected['key_name'] === $entry['key_name'] && $expected['generated_attributes'] === $generated, 'fixture class/order/configuration mismatch');
                foreach ($expected['creating_attributes'] as $attribute) {
                    if (in_array($attribute['name'], $generated, true)) {
                        // random_int has already been replayed. Replacing its result
                        // here would hide a disconnected entropy/fixture channel.
                        if ($attribute['name'] === 'price') {
                            self::require(self::typed($model->getAttribute('price')) === $attribute['value'], 'replayed price entropy differs from fixture');
                        }
                        $model->setAttribute($attribute['name'], self::untyped($attribute['value']));
                    }
                }
                self::require(self::attributes($model->getAttributes()) === $expected['creating_attributes'], 'explicit fixture attributes mismatch');
                // Timestamps are generated after creating; replay only these captured clock inputs.
                foreach ($expected['created_attributes'] as $attribute) {
                    if (in_array($attribute['name'], ['created_at', 'updated_at'], true) && !$model->offsetExists($attribute['name'])) {
                        $model->setAttribute($attribute['name'], self::untyped($attribute['value']));
                    }
                }
                $entry['creating_attributes'] = $expected['creating_attributes'];
            }
            self::$observed['fixtures'][] = $entry;
            self::$pending[spl_object_id($model)] = $index;
        }

        public static function created(\Illuminate\Database\Eloquent\Model $model): void
        {
            try { self::onCreated($model); }
            catch (\Throwable $error) {
                self::$violation ??= 'Fixture tape: created instrumentation failed: '.$error->getMessage();
                throw $error;
            }
        }

        private static function onCreated(\Illuminate\Database\Eloquent\Model $model): void
        {
            $index = self::$pending[spl_object_id($model)] ?? null;
            self::require($index !== null, 'created fixture without creating event');
            $entry = &self::$observed['fixtures'][$index];
            $lookup = $model->getKey();
            if ($model::class === \Bavix\Wallet\Test\Infra\Models\Manager::class) {
                // This source model leaves incrementing=true on its UUID SQL column.
                // SQLite's returned ROWID replaces its public id after insertion;
                // only the captured preinsert UUID locates the actual stored row.
                $keys = array_values(array_filter($entry['creating_attributes'],
                    static fn (array $attribute): bool => $attribute['name'] === $model->getKeyName()));
                self::require(count($keys) === 1 && $keys[0]['value']['type'] === 'string', 'Manager preinsert UUID absent');
                $lookup = self::untyped($keys[0]['value']);
            }
            $row = $model->getConnection()->table($model->getTable())->where($model->getKeyName(), $lookup)->first();
            self::require($row !== null, 'created fixture row absent');
            $entry['created_attributes'] = self::attributes($model->getAttributes());
            $entry['public_key'] = self::typed($model->getKey());
            $entry['stored_row'] = self::attributes((array)$row);
            if (self::replay()) { self::require($entry === self::$expected['fixtures'][$index], 'created fixture/row mismatch'); }
            unset(self::$pending[spl_object_id($model)]);
        }

        public static function finish(): void
        {
            file_put_contents(getenv('JWALLET_FIXTURE_OUTPUT'), json_encode(self::$observed, JSON_PRETTY_PRINT|JSON_THROW_ON_ERROR)."\n");
            self::require(self::$violation === null, self::$violation ?? 'persistent violation');
            self::require(self::$pending === [], 'unfinished fixture creation');
            if (self::replay()) { self::require(self::$observed === self::$expected, 'unconsumed or unequal fixture inputs'); }
        }
    }

    final class FixtureProvider extends \Illuminate\Support\ServiceProvider
    {
        public function boot(): void
        {
            Tape::recordProfile($this->app['config']->get('app.timezone'));
            foreach (['creating', 'created'] as $stage) {
                $this->app['events']->listen('eloquent.'.$stage.': *', static function (string $event, array $payload) use ($stage): void {
                    $model = $payload[0];
                    if (str_starts_with($model::class, 'Bavix\\Wallet\\Test\\Infra\\Models\\')) { Tape::$stage($model); }
                });
            }
        }
    }

    abstract class FixtureTestCase extends \Bavix\Wallet\Test\Infra\TestCase
    {
        protected function setUp(): void
        {
            Tape::begin($this->valueObjectForEvents()->id());
            parent::setUp();
        }

        protected function getPackageProviders($app): array
        {
            return [...parent::getPackageProviders($app), FixtureProvider::class];
        }

        protected function tearDown(): void
        {
            try {
                Tape::recordProfile($this->app['config']->get('app.timezone'));
                Tape::finish();
            } finally { parent::tearDown(); }
        }
    }
}

namespace Bavix\Wallet\Test\Infra\Factories {
    function random_int(int $minimum, int $maximum): int { return \JwalletFixture\Tape::entropy('factory', $minimum, $maximum); }
}

namespace Bavix\Wallet\Test\Units\Domain {
    function random_int(int $minimum, int $maximum): int { return \JwalletFixture\Tape::entropy('test', $minimum, $maximum); }
}
