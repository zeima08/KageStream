"""Horaires de programmation d'enregistrement — fonctions pures, sans GTK."""

from __future__ import annotations

from datetime import datetime, timedelta, time
from typing import Optional


def parse_time_of_day(text: Optional[str]) -> Optional[time]:
    """Parse ``HH:MM`` ou ``HH:MM:SS``. Retourne ``None`` si le texte est invalide."""
    text = (text or "").strip()
    for fmt in ("%H:%M:%S", "%H:%M"):
        try:
            return datetime.strptime(text, fmt).time()
        except ValueError:
            continue
    return None


def next_occurrence(time_of_day: time, reference: datetime) -> datetime:
    """Prochaine occurrence de ``time_of_day`` strictement après ``reference``.

    Si l'heure du jour est déjà passée (ou égale) à ``reference``, bascule
    au lendemain (passage de minuit inclus).
    """
    candidate = reference.replace(
        hour=time_of_day.hour,
        minute=time_of_day.minute,
        second=time_of_day.second,
        microsecond=0,
    )
    if candidate <= reference:
        candidate += timedelta(days=1)
    return candidate
