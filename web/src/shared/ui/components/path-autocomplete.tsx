import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { browseDirectories } from "@/shared/api/project-api";
import type { DirectoryEntry } from "@/shared/api/project-api";

interface PathAutocompleteProps {
  id?: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  required?: boolean;
}

export function PathAutocomplete({
  id,
  value,
  onChange,
  placeholder,
  required,
}: PathAutocompleteProps) {
  const [showDropdown, setShowDropdown] = useState(false);
  const [selectedIndex, setSelectedIndex] = useState(-1);
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const dropdownRef = useRef<HTMLDivElement>(null);

  // Only query when there's at least a "/" or "~" to avoid querying empty
  const shouldQuery = value.length > 0 && (value.startsWith("/") || value.startsWith("~"));

  const browseQuery = useQuery({
    queryKey: ["browse-directories", value],
    queryFn: () => browseDirectories(value),
    enabled: shouldQuery && showDropdown,
    staleTime: 5_000,
    // Debounce: placeholderData keeps previous results while loading
    placeholderData: (prev) => prev,
  });

  const entries: DirectoryEntry[] = browseQuery.data?.entries ?? [];
  // Only show directories
  const dirEntries = entries.filter((e) => e.is_dir);

  function selectEntry(entry: DirectoryEntry) {
    const newPath = entry.path.endsWith("/") ? entry.path : `${entry.path}/`;
    onChange(newPath);
    setSelectedIndex(-1);
    inputRef.current?.focus();
  }

  function handleKeyDown(e: React.KeyboardEvent) {
    if (!showDropdown || dirEntries.length === 0) {
      if (e.key === "ArrowDown" && shouldQuery) {
        setShowDropdown(true);
        e.preventDefault();
      }
      return;
    }

    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        setSelectedIndex((prev) =>
          prev < dirEntries.length - 1 ? prev + 1 : 0,
        );
        break;
      case "ArrowUp":
        e.preventDefault();
        setSelectedIndex((prev) =>
          prev > 0 ? prev - 1 : dirEntries.length - 1,
        );
        break;
      case "Enter":
        if (selectedIndex >= 0 && selectedIndex < dirEntries.length) {
          e.preventDefault();
          selectEntry(dirEntries[selectedIndex]!);
        }
        break;
      case "Tab":
        if (dirEntries.length === 1) {
          e.preventDefault();
          selectEntry(dirEntries[0]!);
        } else if (selectedIndex >= 0 && selectedIndex < dirEntries.length) {
          e.preventDefault();
          selectEntry(dirEntries[selectedIndex]!);
        }
        break;
      case "Escape":
        setShowDropdown(false);
        setSelectedIndex(-1);
        break;
    }
  }

  // Scroll selected item into view
  useEffect(() => {
    if (selectedIndex >= 0 && dropdownRef.current) {
      const items = dropdownRef.current.querySelectorAll(".pac-item");
      const item = items[selectedIndex];
      if (item) {
        item.scrollIntoView({ block: "nearest" });
      }
    }
  }, [selectedIndex]);

  // Close on outside click
  useEffect(() => {
    function handleClickOutside(e: MouseEvent) {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setShowDropdown(false);
      }
    }

    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  return (
    <div ref={containerRef} className="pac-container">
      <input
        ref={inputRef}
        id={id}
        type="text"
        value={value}
        placeholder={placeholder}
        required={required}
        autoComplete="off"
        onChange={(e) => {
          onChange(e.target.value);
          setShowDropdown(true);
          setSelectedIndex(-1);
        }}
        onFocus={() => {
          if (shouldQuery) setShowDropdown(true);
        }}
        onKeyDown={handleKeyDown}
      />

      {showDropdown && dirEntries.length > 0 && (
        <div ref={dropdownRef} className="pac-dropdown">
          {dirEntries.map((entry, idx) => (
            <button
              key={entry.path}
              type="button"
              className={`pac-item${idx === selectedIndex ? " pac-item-selected" : ""}`}
              onMouseDown={(e) => {
                e.preventDefault();
                selectEntry(entry);
              }}
              onMouseEnter={() => setSelectedIndex(idx)}
            >
              <span className="pac-icon">{entry.is_dir ? "dir" : "file"}</span>
              <span className="pac-name">{entry.name}</span>
              <span className="pac-path">{entry.path}</span>
            </button>
          ))}
        </div>
      )}

      {showDropdown && shouldQuery && browseQuery.isFetching && dirEntries.length === 0 && (
        <div className="pac-dropdown">
          <span className="pac-loading">Scanning...</span>
        </div>
      )}
    </div>
  );
}
