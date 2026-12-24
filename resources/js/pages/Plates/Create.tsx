import { Head } from '@inertiajs/react';
import { type DragEvent, useEffect, useRef, useState } from 'react';

interface Props {
    maxKilobytes: number;
}

type Result =
    | { state: 'idle' }
    | { state: 'working'; original: string }
    | { state: 'empty'; original: string }
    | { state: 'done'; original: string; masked: string; count: number };

const buttonClass =
    'min-h-11 cursor-pointer rounded-lg border border-slate-400 bg-white px-4 py-2 font-semibold hover:border-slate-900 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-blue-700';

function failureMessage(status: number, maxMegabytes: number): string {
    switch (status) {
        case 413:
            return `Файл слишком большой. Максимум ${maxMegabytes} МБ.`;
        case 422:
            return `Не получилось прочитать файл. Подойдёт фото JPG, PNG или WebP до ${maxMegabytes} МБ.`;
        case 429:
            return 'Слишком много запросов. Подождите минуту и попробуйте снова.';
        case 503:
            return 'Модель ещё не скачана. Выполните команду model:download и попробуйте снова.';
        default:
            return 'На сервере произошла ошибка. Попробуйте ещё раз.';
    }
}

export default function Create({ maxKilobytes }: Props) {
    const maxMegabytes = Math.floor(maxKilobytes / 1024);
    const input = useRef<HTMLInputElement>(null);
    const request = useRef<AbortController>(null);
    const urls = useRef<string[]>([]);
    const [result, setResult] = useState<Result>({ state: 'idle' });
    const [error, setError] = useState('');
    const [showOriginal, setShowOriginal] = useState(false);
    const [dragging, setDragging] = useState(false);

    function objectUrl(blob: Blob): string {
        const url = URL.createObjectURL(blob);
        urls.current.push(url);

        return url;
    }

    function clear() {
        request.current?.abort();
        urls.current.forEach((url) => URL.revokeObjectURL(url));
        urls.current = [];
    }

    useEffect(() => clear, []);

    function fail(message: string) {
        setResult({ state: 'idle' });
        setError(message);
    }

    async function mask(photo: File) {
        clear();
        setError('');
        setShowOriginal(false);

        if (photo.size > maxKilobytes * 1024) {
            fail(failureMessage(413, maxMegabytes));
            return;
        }

        const current = new AbortController();
        request.current = current;
        const original = objectUrl(photo);
        setResult({ state: 'working', original });

        const body = new FormData();
        body.append('photo', photo);

        try {
            const response = await fetch('/api/mask-plate', {
                method: 'POST',
                body,
                headers: { Accept: 'application/json, image/jpeg' },
                signal: current.signal,
            });

            if (!response.ok) {
                fail(failureMessage(response.status, maxMegabytes));
                return;
            }

            const count = Number(response.headers.get('x-plates-found'));
            const blob = await response.blob();

            setResult(
                count > 0 ? { state: 'done', original, masked: objectUrl(blob), count } : { state: 'empty', original },
            );
        } catch {
            if (!current.signal.aborted) {
                fail('Нет связи с сервером. Проверьте, что приложение запущено.');
            }
        }
    }

    function drop(event: DragEvent) {
        event.preventDefault();
        setDragging(false);

        const photo = event.dataTransfer.files[0];

        if (photo) {
            void mask(photo);
        }
    }

    const working = result.state === 'working';
    const masked = result.state === 'done' && !showOriginal;

    return (
        <>
            <Head title="Скрыть номер на фото" />

            <div
                className="min-h-screen bg-slate-200 px-5 py-10 text-[17px] text-slate-900"
                onDragOver={(event) => {
                    event.preventDefault();
                    setDragging(true);
                }}
                onDragLeave={() => setDragging(false)}
                onDrop={drop}
            >
                <main className="mx-auto flex max-w-[860px] flex-col gap-5">
                    <header className="flex flex-col gap-1.5">
                        <h1 className="text-[34px] leading-tight font-semibold tracking-tight">Скрыть номер на фото</h1>
                        <p className="text-slate-600">
                            Загрузите фото машины, и номер закроет табличка «laravel-rust».
                        </p>
                    </header>

                    <input
                        ref={input}
                        id="photo"
                        type="file"
                        accept="image/jpeg,image/png,image/webp"
                        className="peer sr-only"
                        onChange={(event) => {
                            const photo = event.target.files?.[0];
                            event.target.value = '';

                            if (photo) {
                                void mask(photo);
                            }
                        }}
                    />

                    {result.state === 'idle' && (
                        <label
                            htmlFor="photo"
                            className={`flex min-h-64 cursor-pointer flex-col items-center justify-center gap-1.5 rounded-xl border-2 border-dashed p-6 text-center peer-focus-visible:outline-3 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-blue-700 hover:border-blue-700 ${
                                dragging ? 'border-blue-700 bg-blue-50' : 'border-slate-400 bg-white'
                            }`}
                        >
                            <strong className="text-xl font-semibold">Выберите фото или перетащите его сюда</strong>
                            <span className="text-slate-600">JPG, PNG или WebP, до {maxMegabytes} МБ</span>
                        </label>
                    )}

                    <p
                        role="status"
                        className={`min-h-6 font-semibold ${error || result.state === 'empty' ? 'text-red-800' : ''}`}
                    >
                        {error}
                        {working && 'Ищем номер…'}
                        {result.state === 'empty' &&
                            'Номер не найден, фото не изменено. Попробуйте снимок крупнее или чётче.'}
                        {result.state === 'done' && `Готово. Скрыто номеров: ${result.count}`}
                    </p>

                    {result.state !== 'idle' && (
                        <>
                            <img
                                src={masked ? result.masked : result.original}
                                alt={masked ? 'Фото со скрытыми номерами' : 'Исходное фото'}
                                className={`max-h-[70vh] w-full rounded-xl bg-slate-300 object-contain ${working ? 'animate-pulse motion-reduce:animate-none' : ''}`}
                            />

                            <div className="flex flex-wrap gap-2.5">
                                {result.state === 'done' && (
                                    <>
                                        <a
                                            href={result.masked}
                                            download="masked.jpg"
                                            className="flex min-h-11 items-center rounded-lg bg-slate-900 px-4 py-2 font-semibold text-white hover:bg-black focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-blue-700"
                                        >
                                            Скачать результат
                                        </a>
                                        <button
                                            type="button"
                                            className={buttonClass}
                                            onClick={() => setShowOriginal(!showOriginal)}
                                        >
                                            {showOriginal ? 'Показать результат' : 'Показать оригинал'}
                                        </button>
                                    </>
                                )}
                                <button type="button" className={buttonClass} onClick={() => input.current?.click()}>
                                    Выбрать другое фото
                                </button>
                            </div>
                        </>
                    )}
                </main>
            </div>
        </>
    );
}
